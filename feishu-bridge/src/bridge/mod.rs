//! `feishu-bridge run`: Claude Code sessions in Herdr, one Feishu topic each.
//!
//! - An @-mention of the bot outside a topic opens a topic under the
//!   message, whatever it asked. The topic belongs to one Claude Code
//!   session, which starts in a tab of the Herdr session (`flow`) with the
//!   first message meant for it: the @-mention's own words, or the next
//!   message in the topic. Another @-mention opens another topic.
//! - An @-mention inside a topic someone else opened makes that topic the
//!   session's: the discussion so far goes to Claude Code with the owner's
//!   words, and from then on only the owner's @-mentions there go to it,
//!   each with what was said since.
//! - A message in the topic goes to that session through Herdr, as typed.
//!   With no tab open, the session is resumed in a new one first.
//! - The session's own log is what the topic shows (`sweep`), whichever
//!   side typed: the topic, the desk or the phone.
//! - A tab the bridge opened closes once the session has sat idle past its
//!   prompt cache, as on the phone.
//! - `//resume` in a new topic carries an earlier session on there. A
//!   session another topic has moves over, and that topic is left alone
//!   from then on.
//!
//! Only the owner's messages and clicks count; everyone else's are dropped
//! without being read, unless the owner quotes one, or @-mentions the bot in
//! their topic: then their words are read back to go with the owner's. Work runs one topic at a time, in order, so two
//! quick messages never open two tabs.

pub mod feishu;
pub mod outbox;
pub mod render;
#[cfg(test)]
mod tests;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use anyhow::{Context, Result, anyhow, bail};
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tracing::{debug, info, warn};

use crate::claude_home::{self, ClaudeHome, OpenSession};
use crate::herdr::{self, AgentExt, Herdr};
use crate::host::LocalHost;
use crate::lark::api as lark_api;
use crate::lark::content;
use crate::lark::event::{self, Event, MessageEvent, Text};
use crate::lark::ws::Handler;
use crate::router::{self, Command, Route};
use crate::state::{
    DialogCard, Group, HistoryCard, Live, LiveCard, Mark, SideCard, State, Store, TURN_CARDS_KEPT,
    Topic, TurnCard, TurnView, Waiting,
};
use crate::transcript::{Entry, EntryKind, READER, Scanner, Transcript};
use feishu::{Feishu, Threads, mark, post_card, post_markdown, uuid};
use muxview_core::{
    AgentHome, AgentHost, AgentIdleTabs, AgentKind, AgentRemote, AgentScreenText,
    AgentStartOptions, ClaudeInputBox, ClaudeNewSession, ClaudeScreens, ClaudeScreensBackground,
    ClaudeScreensFront, ClaudeScreensSideQuestion, ClaudeScreensStep, ClaudeWayBack, HerdrAgent,
    HerdrAgentStatus, HerdrCLI, LoginEnvHost, PaneSessionMemory, PaneSessionMemoryLook,
};
use outbox::State as Sending;

/// How often the logs and tabs are looked over.
pub const SWEEP_EVERY: Duration = Duration::from_secs(2);
/// Claude Code's prompt cache on a subscription: a session idle this long
/// holds nothing its log does not, and its tab can go (`AgentIdleTabs`).
pub const IDLE_AFTER: Duration = Duration::from_secs(AgentIdleTabs::IDLE_AFTER_SECONDS as u64);
/// A conversation big enough for idle compaction may keep that summary in
/// memory only, so it keeps its tab longer.
pub const BIG_IDLE_AFTER: Duration =
    Duration::from_secs(AgentIdleTabs::BIG_IDLE_AFTER_SECONDS as u64);
pub const COMPACTABLE_TOKENS: u64 = AgentIdleTabs::COMPACTABLE_TOKENS as u64;
/// Changes to a live card refused in a row before it is left as it is
/// until its turn ends.
pub const LIVE_REFUSALS: u32 = 3;
/// Looks that find no answer for a marked message and the agent in no turn
/// before the mark goes anyway: nothing more is coming.
pub const MARK_IDLE_LOOKS: u32 = 3;
/// Looks (one per sweep) without the agent or its log before a message is
/// taken as never read: Herdr names a new pane's agent a moment after
/// `agent start` returns.
pub const QUIT_LOOKS: usize = 5;
/// Returns pressed after Herdr's own, while a typed message stays in
/// Claude Code's box.
pub const EXTRA_RETURNS: usize = 2;
/// How many lines of a dialog its card shows: the end of a longer one.
pub const DIALOG_MAX_LINES: i32 = 40;
/// How many steps under way a card shows, from the working line up.
pub const MOST_STEPS: usize = 8;
/// How many lines under a step a card shows; an agent under way lists its
/// own steps under its line, and they change as it goes.
pub const STEP_LINES: usize = 12;
/// A session whose log has been still this long when the bridge starts
/// again has nothing to show: its last turn no longer matters, and a
/// message in the topic picks it up when it does.
pub const QUIET_AFTER: Duration = Duration::from_secs(60 * 60);

/// Work for one topic, done in order.
#[derive(Debug)]
pub enum Job {
    /// An @-mention outside a topic: it opens one.
    Mention {
        message_id: String,
        chat_id: String,
        text: Text,
        /// The message it quotes (Feishu's reply), whose words go with it.
        quoted: Option<String>,
    },
    /// An @-mention inside a topic someone else opened (`root`, the job's
    /// key, is that topic's first message): the topic becomes a session's.
    Join {
        message_id: String,
        chat_id: String,
        thread_id: String,
        text: Text,
        quoted: Option<String>,
    },
    /// A message in a topic the bridge keeps.
    Message {
        message_id: String,
        text: Text,
        quoted: Option<String>,
    },
    /// A dialog button: keys to send if the dialog on screen is still the
    /// one the button was made for.
    Answer { keys: String, fingerprint: String },
    /// A side-question card's button: keys to send if the `/btw` panel on
    /// screen is still the one the card was made for.
    Side { keys: String, fingerprint: String },
    /// A session picked from `//resume`'s list, to carry on in the topic.
    Resume { session_id: String },
    /// A history card's button: the exchange and page to show, or none to fold.
    Page { spot: Option<render::Spot> },
    /// A turn card's button: its main view, or a page of its whole output.
    /// `message_id` is the card that was tapped.
    TurnView {
        ordinal: usize,
        view: TurnView,
        message_id: Option<String>,
    },
}

/// How a session's log is being followed.
struct Tail {
    path: PathBuf,
    offset: u64,
    scanner: Scanner,
    status: Option<HerdrAgentStatus>,
}

pub struct Bridge<F: Feishu, H: AgentHost + Clone + 'static> {
    feishu: Threads<F>,
    /// Where Herdr and the agents run: this computer.
    host: H,
    /// The Herdr session the bridge opens its tabs in.
    session: String,
    claude: ClaudeHome,
    store: Store,
    state: Mutex<State>,
    owner: String,
    bot: String,
    /// The app's own id, which its messages carry as their sender.
    app_id: String,
    /// The names of each chat's people, by `open_id`, as Feishu last listed them.
    names: Mutex<HashMap<String, HashMap<String, String>>>,
    /// Start Herdr's server as a systemd unit of its own.
    systemd: bool,
    /// Where sessions start in a group that has not picked a folder.
    default_dir: Option<String>,
    /// The config's model, effort and Ultracode, given to every session the
    /// bridge starts or resumes.
    start: AgentStartOptions,
    workers: Mutex<HashMap<String, mpsc::UnboundedSender<Job>>>,
    tails: tokio::sync::Mutex<HashMap<String, Tail>>,
    /// Topics from before the bridge started whose log it has not read
    /// since: their first look posts only where the session stands (see
    /// [`latest_only`]).
    behind: Mutex<HashSet<String>>,
    /// Each topic's earlier conversation, as its history card pages it.
    histories: Mutex<HashMap<String, Arc<Vec<render::Exchange>>>>,
    /// The session a `/clear` began each one from, as far as its log has
    /// said for good.
    parents: Mutex<HashMap<String, Option<String>>>,
}

/// Hands Feishu's pushes to the bridge.
pub struct Pushes<F: Feishu + 'static, H: AgentHost + Clone + 'static>(pub Arc<Bridge<F, H>>);

impl<F: Feishu + 'static, H: AgentHost + Clone + 'static> Handler for Pushes<F, H> {
    fn handle(&self, payload: &[u8]) -> Option<Value> {
        self.0.push(payload)
    }
}

pub struct Settings {
    pub session: String,
    pub owner: String,
    pub bot: String,
    pub app_id: String,
    pub claude: ClaudeHome,
    pub store: Store,
    pub systemd: bool,
    pub default_dir: Option<String>,
    pub start: AgentStartOptions,
}

impl<F: Feishu + 'static, H: AgentHost + Clone + 'static> Bridge<F, H> {
    pub fn new(feishu: F, host: H, settings: Settings) -> Result<Arc<Self>> {
        let state = settings.store.load()?;
        let behind = state.topics.keys().cloned().collect();
        Ok(Arc::new(Bridge {
            feishu: Threads::new(feishu),
            host,
            session: settings.session,
            claude: settings.claude,
            store: settings.store,
            state: Mutex::new(state),
            owner: settings.owner,
            bot: settings.bot,
            app_id: settings.app_id,
            names: Mutex::new(HashMap::new()),
            systemd: settings.systemd,
            default_dir: settings.default_dir,
            start: settings.start,
            workers: Mutex::new(HashMap::new()),
            tails: tokio::sync::Mutex::new(HashMap::new()),
            behind: Mutex::new(behind),
            histories: Mutex::new(HashMap::new()),
            parents: Mutex::new(HashMap::new()),
        }))
    }

    fn herdr(&self, session: &str) -> Herdr<H> {
        Herdr::new(session, self.host.clone())
    }

    /// Changes the state and writes it out.
    fn update<T>(&self, change: impl FnOnce(&mut State) -> T) -> T {
        let mut state = self.state.lock().unwrap();
        // The thread each topic's replies landed in, once known.
        for (root, thread) in self.feishu.take_seen() {
            if let Some(t) = state.topics.get_mut(&root) {
                t.thread_id.get_or_insert(thread);
            }
        }
        let result = change(&mut state);
        if let Err(error) = self.store.save(&state) {
            warn!("saving the state: {error:#}");
        }
        result
    }

    fn topic(&self, root: &str) -> Option<Topic> {
        self.state.lock().unwrap().topics.get(root).cloned()
    }

    // ---- Pushes ----------------------------------------------------------

    /// One push from Feishu. Runs on the connection's task, so it only
    /// sorts: the work goes to the topic's worker.
    fn push(self: &Arc<Self>, payload: &[u8]) -> Option<Value> {
        let (job, answer) = self.accept(payload);
        if let Some((root, job)) = job {
            self.send(&root, job);
        }
        answer
    }

    /// What a push asks for: a job for a topic's worker, and the answer
    /// Feishu waits for (a toast, for a click).
    fn accept(&self, payload: &[u8]) -> (Option<(String, Job)>, Option<Value>) {
        let event = match event::parse(payload) {
            Ok(event) => event,
            Err(error) => {
                warn!("unreadable push: {error:#}");
                return (None, None);
            }
        };
        match event {
            Event::Message(message) => {
                if message.sender_open_id.as_deref() != Some(self.owner.as_str()) {
                    // Someone else's: not read, not kept.
                    debug!("dropped a message from someone other than the owner");
                    return (None, None);
                }
                // Remembered on disk before anything is typed, so a repeated
                // push can never type it twice.
                if !self.update(|state| state.first_time(&message.message_id)) {
                    return (None, None);
                }
                (self.sort(message), None)
            }
            Event::CardAction(click) => {
                if click.operator_open_id.as_deref() != Some(self.owner.as_str()) {
                    return (
                        None,
                        Some(toast("warning", "Only the bridge's owner can use this.")),
                    );
                }
                let value = &click.value;
                // A card of a topic whose session went on elsewhere is as
                // dead as one with no topic.
                let root = value["topic"]
                    .as_str()
                    .filter(|root| self.state.lock().unwrap().topics.contains_key(*root))
                    .map(str::to_string);
                let Some(root) = root else {
                    return (
                        None,
                        Some(toast("info", "This button does nothing any more.")),
                    );
                };
                if let (Some(keys), Some(fingerprint)) =
                    (value["keys"].as_str(), value["dialog"].as_str())
                {
                    let job = Job::Answer {
                        keys: keys.to_string(),
                        fingerprint: fingerprint.to_string(),
                    };
                    return (Some((root, job)), Some(toast("info", "Sending…")));
                }
                if let (Some(keys), Some(fingerprint)) =
                    (value["keys"].as_str(), value["side"].as_str())
                {
                    let job = Job::Side {
                        keys: keys.to_string(),
                        fingerprint: fingerprint.to_string(),
                    };
                    return (Some((root, job)), Some(toast("info", "Sending…")));
                }
                if let Some(session_id) = value["resume"].as_str() {
                    let job = Job::Resume {
                        session_id: session_id.to_string(),
                    };
                    return (Some((root, job)), None);
                }
                if let (Some(ordinal), Ok(view)) = (
                    value["turn"].as_u64().and_then(|n| usize::try_from(n).ok()),
                    serde_json::from_value::<TurnView>(value["view"].clone()),
                ) {
                    let job = Job::TurnView {
                        ordinal,
                        view,
                        message_id: click.message_id.clone(),
                    };
                    return (Some((root, job)), None);
                }
                if let Some(to) = value.get("history") {
                    let spot = serde_json::from_value::<Option<render::Spot>>(to.clone())
                        .ok()
                        .flatten();
                    // Paging answers with the card itself, so no toast.
                    return (Some((root, Job::Page { spot })), None);
                }
                (
                    None,
                    Some(toast("info", "This button does nothing any more.")),
                )
            }
            Event::Other(_) => (None, None),
        }
    }

    fn sort(&self, message: MessageEvent) -> Option<(String, Job)> {
        let text = message.text(&self.bot);
        // The topic it sits in: by its thread, or by its root (a topic whose
        // first reply has not come back has no thread on record yet).
        let (topic, released) = {
            let state = self.state.lock().unwrap();
            let by_thread = message.thread_id.as_ref().and_then(|thread| {
                state
                    .topics
                    .iter()
                    .find(|(_, t)| t.thread_id.as_ref() == Some(thread))
                    .map(|(root, _)| root.clone())
            });
            let topic = by_thread
                .or_else(|| {
                    message
                        .root_id
                        .clone()
                        .filter(|root| state.topics.contains_key(root))
                })
                .map(|root| {
                    let shared = state.topics[&root].shared;
                    (root, shared)
                });
            let released = message
                .root_id
                .as_ref()
                .is_some_and(|root| state.released.contains(root));
            (topic, released)
        };
        match topic {
            // In a topic someone else opened, the owner talks with the
            // people there too: only an @-mention, or a `//` command
            // (`//dir` answering the bridge, `//stop`), is for the bridge.
            Some((_, true))
                if !message.mentions(&self.bot)
                    && !matches!(&text, Text::Plain(t) if matches!(router::route(t), Route::Bridge(_))) =>
            {
                None
            }
            Some((root, _)) => {
                let job = Job::Message {
                    quoted: message.quoted(Some(&root)),
                    message_id: message.message_id,
                    text,
                };
                Some((root, job))
            }
            // In the chat itself, or a reply there that quotes a message;
            // not inside a topic someone else opened.
            None if message.mentions(&self.bot)
                && (message.root_id.is_none() || message.thread_id.is_none()) =>
            {
                let job = Job::Mention {
                    quoted: message.quoted(None),
                    message_id: message.message_id.clone(),
                    chat_id: message.chat_id.clone(),
                    text,
                };
                Some((message.message_id, job))
            }
            // Inside a topic someone else opened; one whose session went on
            // in another topic stays as it was left.
            None if message.mentions(&self.bot) && !released => {
                let root = message.root_id.clone()?;
                let job = Job::Join {
                    quoted: message.quoted(Some(&root)),
                    message_id: message.message_id,
                    chat_id: message.chat_id,
                    thread_id: message.thread_id?,
                    text,
                };
                Some((root, job))
            }
            None => None,
        }
    }

    /// Queues a job on the topic's worker, starting one if needed.
    fn send(self: &Arc<Self>, root: &str, job: Job) {
        let mut workers = self.workers.lock().unwrap();
        let job = match workers.get(root) {
            Some(worker) => match worker.send(job) {
                Ok(()) => return,
                Err(mpsc::error::SendError(job)) => job,
            },
            None => job,
        };
        let (worker, mut jobs) = mpsc::unbounded_channel();
        worker.send(job).expect("the receiver is right here");
        workers.insert(root.to_string(), worker);
        drop(workers);
        let bridge = Arc::clone(self);
        let root = root.to_string();
        tokio::spawn(async move {
            while let Some(job) = jobs.recv().await {
                if let Err(error) = bridge.work(&root, job).await {
                    warn!("topic {root}: {error:#}");
                }
            }
        });
    }

    // ---- Work, one topic at a time ---------------------------------------

    pub async fn work(&self, root: &str, job: Job) -> Result<()> {
        match job {
            Job::Mention {
                message_id,
                chat_id,
                text,
                quoted,
            } => self.mention(&message_id, &chat_id, text, quoted).await,
            Job::Join {
                message_id,
                chat_id,
                thread_id,
                text,
                quoted,
            } => {
                self.join(root, &message_id, &chat_id, &thread_id, text, quoted)
                    .await
            }
            Job::Message {
                message_id,
                text,
                quoted,
            } => self.message(root, &message_id, text, quoted).await,
            Job::Answer { keys, fingerprint } => self.answer(root, &keys, &fingerprint).await,
            Job::Side { keys, fingerprint } => self.side_keys(root, &keys, &fingerprint).await,
            Job::Resume { session_id } => self.bind(root, None, &session_id).await,
            Job::Page { spot } => self.page(root, spot).await,
            Job::TurnView {
                ordinal,
                view,
                message_id,
            } => {
                self.turn_view(root, ordinal, view, message_id.as_deref())
                    .await
            }
        }
    }

    /// An @-mention opens a topic, whatever it asked, so the next message
    /// can go straight into it. Its session id is picked now; the session
    /// starts with the first message meant for Claude Code.
    async fn mention(
        &self,
        root: &str,
        chat_id: &str,
        text: Text,
        quoted: Option<String>,
    ) -> Result<()> {
        let cwd = self.group_folder(chat_id);
        self.update(|state| {
            state.topics.entry(root.into()).or_insert_with(|| {
                let session_id = uuid::Uuid::new_v4().to_string();
                Topic::new(chat_id, None, &session_id, cwd.as_deref())
            });
        });
        self.message(root, root, text, quoted).await
    }

    /// An @-mention inside a topic someone else opened: that topic becomes
    /// a session's, and the bridge answers in it.
    async fn join(
        &self,
        root: &str,
        message_id: &str,
        chat_id: &str,
        thread_id: &str,
        text: Text,
        quoted: Option<String>,
    ) -> Result<()> {
        let cwd = self.group_folder(chat_id);
        self.update(|state| {
            state.topics.entry(root.into()).or_insert_with(|| {
                let session_id = uuid::Uuid::new_v4().to_string();
                let mut topic =
                    Topic::new(chat_id, Some(thread_id.into()), &session_id, cwd.as_deref());
                topic.shared = true;
                topic
            });
        });
        self.message(root, message_id, text, quoted).await
    }

    /// The folder new sessions in a group start in: the one `//dir` picked,
    /// or the configured default while it exists.
    fn group_folder(&self, chat_id: &str) -> Option<String> {
        let picked = self
            .state
            .lock()
            .unwrap()
            .groups
            .get(chat_id)
            .map(|g| g.cwd.clone());
        picked.or_else(|| {
            let default = self.default_dir.as_deref()?;
            match crate::config::folder(default) {
                Ok(folder) => Some(folder),
                Err(error) => {
                    warn!("default_dir: {error:#}");
                    None
                }
            }
        })
    }

    /// A message in a topic, the @-mention that opened it included. What it
    /// quotes goes to Claude Code with it, above the owner's words.
    async fn message(
        &self,
        root: &str,
        message_id: &str,
        text: Text,
        quoted: Option<String>,
    ) -> Result<()> {
        let Some(topic) = self.topic(root) else {
            return Ok(());
        };
        let text = match text {
            Text::Plain(text) => text,
            Text::Unsupported(kind) => {
                return self
                    .refuse(
                        root,
                        message_id,
                        &format!("A {kind} can't go to Claude Code from here."),
                    )
                    .await;
            }
        };
        // The owner's own words say what the message is for: a bridge
        // command with a quote is still the command.
        let route = router::route(&text);
        if let Route::Bridge(command) = route {
            return self.command(root, &topic, message_id, command).await;
        }
        // Claude Code reads a `/` command only at the start of the message,
        // and what follows as its arguments: a quote can't go with one.
        let command = matches!(route, Route::Agent(words) if words.starts_with('/'));
        if command && quoted.is_some() {
            return self
                .refuse(
                    root,
                    message_id,
                    "A `/` command goes to Claude Code as typed, so it can't take a quote; send it without one.",
                )
                .await;
        }
        let quote = match &quoted {
            Some(id) => match self.quote(&topic.chat_id, id).await {
                Ok(quote) => Some(quote),
                Err(why) => return self.refuse(root, message_id, &why).await,
            },
            None => None,
        };
        // A quote sent with no words of the owner's waits for the next
        // message, which asks about it (a `/` command goes past it).
        let held = topic.held_quote.clone().filter(|_| !command);
        if route == Route::Agent("")
            && let Some(quote) = &quote
        {
            let joined = match &held {
                Some(earlier) => format!("{earlier}\n\n{quote}"),
                None => quote.clone(),
            };
            self.update(|s| {
                if let Some(t) = s.topics.get_mut(root) {
                    t.held_quote = Some(joined);
                }
            });
        }
        // In a topic someone else opened, what was said there since the
        // session last heard goes first.
        let (discussion, heard) = match route {
            Route::Agent(words) if topic.shared && !command && !words.is_empty() => {
                match self.discussion(&topic, message_id).await {
                    Ok(found) => found,
                    Err(why) => return self.refuse(root, message_id, &why).await,
                }
            }
            _ => (None, None),
        };
        let quotes: Vec<&str> = discussion
            .iter()
            .chain(held.iter())
            .chain(quote.iter())
            .map(String::as_str)
            .collect();
        let composed;
        let route = match route {
            Route::Agent(words) if !words.is_empty() && !quotes.is_empty() => {
                composed = with_quotes(&quotes, words);
                Route::Agent(composed.as_str())
            }
            route => route,
        };
        let holding = held.is_some();
        match route {
            Route::Bridge(_) => unreachable!("answered above"),
            Route::Agent("") => match &topic.cwd {
                Some(cwd) => {
                    // The topic opens with its folder, and nothing more.
                    self.say(root, &format!("`{cwd}`")).await
                }
                None => self.say(root, &self.folder_question()).await,
            },
            Route::Agent(text) if topic.cwd.is_none() => {
                if topic.waiting.is_some() {
                    return self
                        .refuse(
                            root,
                            message_id,
                            "Pick the folder first: `//dir /path/to/project`.",
                        )
                        .await;
                }
                self.update(|state| {
                    if let Some(t) = state.topics.get_mut(root) {
                        t.waiting = Some(Waiting {
                            message_id: message_id.into(),
                            text: text.into(),
                        });
                        // It waits with the message now.
                        t.held_quote = None;
                        if heard.is_some() {
                            t.thread_upto = heard;
                        }
                    }
                });
                self.say(root, &self.folder_question()).await
            }
            Route::Agent(text) => {
                let sent = self.prompt(root, &topic, message_id, text).await?;
                if sent && (holding || heard.is_some()) {
                    self.update(|s| {
                        if let Some(t) = s.topics.get_mut(root) {
                            if holding {
                                t.held_quote = None;
                            }
                            if heard.is_some() {
                                t.thread_upto = heard;
                            }
                        }
                    });
                }
                Ok(())
            }
        }
    }

    /// The words of the message the owner quoted, for Claude Code: the
    /// bridge's own card from what it showed, anything else as Feishu gives
    /// it back. Err says why it can't go, for the owner.
    async fn quote(&self, chat_id: &str, message_id: &str) -> std::result::Result<String, String> {
        let own = {
            let state = self.state.lock().unwrap();
            state.topics.values().find_map(|t| {
                let turn = t
                    .live
                    .as_ref()
                    .filter(|l| l.cards.iter().any(|c| c.message_id == message_id))
                    .map(|l| (&t.session_id, l.ordinal, (Some(l.at), None)))
                    .or_else(|| {
                        t.turn_cards
                            .iter()
                            .find(|c| c.message_id == message_id)
                            .map(|c| {
                                let session = c.session.as_ref().unwrap_or(&t.session_id);
                                (session, c.ordinal, (c.at, c.len))
                            })
                    });
                if let Some((session, ordinal, span)) = turn {
                    return Some(OwnCard::Turn(session.clone(), ordinal, span));
                }
                if let Some(card) = t
                    .dialog_card
                    .as_ref()
                    .filter(|c| c.message_id == message_id)
                {
                    return Some(OwnCard::Dialog(card.text.clone()));
                }
                t.history
                    .as_ref()
                    .filter(|h| h.message_id == message_id)
                    .map(|_| OwnCard::History)
            })
        };
        match own {
            Some(OwnCard::Turn(session_id, ordinal, span)) => {
                let run = self
                    .run_of(&session_id, ordinal, span)
                    .map_err(|e| format!("The quoted turn could not be read: {e:#}"))?;
                // Its answers, as its card shows them; the tools' output stays
                // in the conversation Claude Code already has.
                let words: Vec<&str> = run
                    .iter()
                    .filter(|e| e.kind == EntryKind::Assistant)
                    .map(|e| e.text.trim())
                    .filter(|t| !t.is_empty())
                    .collect();
                if words.is_empty() {
                    return Err("The quoted turn has no answer yet to quote.".into());
                }
                return Ok(words.join("\n\n"));
            }
            Some(OwnCard::Dialog(text)) => return Ok(text),
            Some(OwnCard::History) => {
                return Err(
                    "The earlier conversation's card can't be quoted as a whole; copy the part you mean."
                        .into(),
                );
            }
            None => {}
        }
        let fetched = self
            .feishu
            .message(message_id)
            .await
            .map_err(|e| format!("Feishu did not give the bridge the quoted message: {e:#}"))?;
        if fetched.deleted {
            return Err("The quoted message was recalled.".into());
        }
        let text = match event::text_of(
            &fetched.msg_type,
            &fetched.content,
            &fetched.mentions,
            &self.bot,
        ) {
            Text::Plain(text) if !text.is_empty() => text,
            Text::Plain(_) => return Err("The quoted message has no words to send.".into()),
            Text::Unsupported(kind) if kind == "card" => {
                return Err(
                    "Feishu gives the bridge only a stand-in for the quoted card; copy the part you mean."
                        .into(),
                );
            }
            Text::Unsupported(kind) => {
                return Err(format!(
                    "The quoted {kind} can't go to Claude Code from here."
                ));
            }
        };
        let names = self.names(chat_id, &[&fetched]).await;
        Ok(match self.speaker(&fetched, &names, &mut Vec::new()) {
            Some(who) => format!("{who}: {text}"),
            None => text,
        })
    }

    /// What was said in a shared topic since its session last heard, up to
    /// the owner's message `message_id`: each message as "Name: words", the
    /// bridge's own left out (the session has them). Also the time the
    /// session will have heard up to once this goes. Err says why it can't.
    async fn discussion(
        &self,
        topic: &Topic,
        message_id: &str,
    ) -> std::result::Result<(Option<String>, Option<u64>), String> {
        let thread = topic
            .thread_id
            .as_deref()
            .ok_or("Feishu has not said which topic this is.")?;
        let all =
            self.feishu.thread(thread).await.map_err(|e| {
                format!("Feishu did not give the bridge this topic's messages: {e:#}")
            })?;
        let now = all.iter().position(|m| m.message_id == message_id);
        // The owner's own words to the bridge (an @-mention, a `//`
        // command) were for it, not the people there: sent, or answered.
        let to_the_bridge = |m: &lark_api::Fetched| {
            m.sender_id == self.owner
                && (m
                    .mentions
                    .iter()
                    .any(|x| x.open_id.as_deref() == Some(&self.bot))
                    || matches!(
                        event::text_of(&m.msg_type, &m.content, &m.mentions, &self.bot),
                        Text::Plain(t) if t.starts_with("//")
                    ))
        };
        let new: Vec<&lark_api::Fetched> = all[..now.unwrap_or(all.len())]
            .iter()
            .filter(|m| topic.thread_upto.is_none_or(|upto| m.create_time > upto))
            .filter(|m| !m.deleted && m.msg_type != "system" && !to_the_bridge(m))
            .collect();
        let names = self.names(&topic.chat_id, &new).await;
        let mut strangers = Vec::new();
        let said: Vec<String> = new
            .iter()
            .filter_map(|m| {
                let who = self.speaker(m, &names, &mut strangers)?;
                let words = event::context_text(&m.msg_type, &m.content, &m.mentions, &self.bot);
                (!words.is_empty()).then(|| format!("{who}: {words}"))
            })
            .collect();
        let upto = now
            .map(|i| all[i].create_time)
            .or(new.last().map(|m| m.create_time));
        Ok(((!said.is_empty()).then(|| said.join("\n\n")), upto))
    }

    /// How a message's sender reads in what goes to Claude Code: their name
    /// in the chat, "Member N" while Feishu gives none, "Bot" for another
    /// app; None for the bridge's own messages.
    fn speaker(
        &self,
        message: &lark_api::Fetched,
        names: &HashMap<String, String>,
        strangers: &mut Vec<String>,
    ) -> Option<String> {
        if message.sender_type == "app" {
            return (message.sender_id != self.app_id).then(|| "Bot".to_string());
        }
        if let Some(name) = names.get(&message.sender_id) {
            return Some(name.clone());
        }
        let n = match strangers.iter().position(|id| *id == message.sender_id) {
            Some(i) => i + 1,
            None => {
                strangers.push(message.sender_id.clone());
                strangers.len()
            }
        };
        Some(format!("Member {n}"))
    }

    /// The names of a chat's people, read again from Feishu when one of
    /// these messages' senders is not among them.
    async fn names(
        &self,
        chat_id: &str,
        messages: &[&lark_api::Fetched],
    ) -> HashMap<String, String> {
        let missing = {
            let names = self.names.lock().unwrap();
            let known = names.get(chat_id);
            messages
                .iter()
                .filter(|m| m.sender_type == "user")
                .any(|m| known.is_none_or(|k| !k.contains_key(&m.sender_id)))
        };
        if missing {
            match self.feishu.members(chat_id).await {
                Ok(members) => {
                    self.names
                        .lock()
                        .unwrap()
                        .insert(chat_id.to_string(), members.into_iter().collect());
                }
                Err(error) => warn!(
                    "names in {chat_id}: {error:#} (`feishu-bridge grant` adds im:chat.members:read)"
                ),
            }
        }
        self.names
            .lock()
            .unwrap()
            .get(chat_id)
            .cloned()
            .unwrap_or_default()
    }

    async fn command(
        &self,
        root: &str,
        topic: &Topic,
        message_id: &str,
        command: Command<'_>,
    ) -> Result<()> {
        match command {
            Command::Help => {
                let lines: Vec<String> = Command::ALL
                    .iter()
                    .map(|(name, what)| format!("- `//{name}` {what}"))
                    .collect();
                self.say(root, &format!(
                    "Everything else goes to Claude Code as typed, `/` commands included.\n\n{}",
                    lines.join("\n")
                ))
                .await
            }
            Command::Unknown(word) => {
                self.refuse(
                    root,
                    message_id,
                    &format!("`//{word}` is not a bridge command; `//help` lists them."),
                )
                .await
            }
            Command::Stop => self.stop(root, message_id).await,
            Command::Dir(path) => self.dir(root, topic, message_id, path).await,
            Command::Resume(name) => self.resume(root, topic, message_id, name).await,
        }
    }

    /// `//resume`: the sessions of the topic's folder to pick from, or the
    /// one named (a whole id, or its start), carried on in this topic.
    async fn resume(&self, root: &str, topic: &Topic, message_id: &str, name: &str) -> Result<()> {
        if self.begun(topic).await? {
            return self
                .refuse(
                    root,
                    message_id,
                    "Only a new topic can carry on an earlier session.",
                )
                .await;
        }
        if !name.is_empty() {
            let ids = self.claude.sessions_named(name);
            return match ids.as_slice() {
                [id] => self.bind(root, Some(message_id), id).await,
                [] => {
                    self.refuse(root, message_id, &format!("No session `{name}`."))
                        .await
                }
                many => {
                    let why = format!(
                        "`{name}` names {} sessions; give more of its id.",
                        many.len()
                    );
                    self.refuse(root, message_id, &why).await
                }
            };
        }
        let Some(cwd) = topic.cwd.clone() else {
            return self.say(root, &self.folder_question()).await;
        };
        let sessions = self.claude.sessions_in(Path::new(&cwd), 8);
        if sessions.is_empty() {
            return self
                .refuse(
                    root,
                    message_id,
                    &format!("No earlier sessions in `{cwd}`."),
                )
                .await;
        }
        let now = SystemTime::now();
        let mut elements = vec![content::markdown(&format!(
            "<font color='grey'>{cwd}</font>"
        ))];
        elements.extend(sessions.iter().map(|session| {
            let age = now.duration_since(session.modified).unwrap_or_default();
            let title = session.title.as_deref().unwrap_or(&session.id);
            content::callback_button(
                &button_label(&format!("{title} · {}", ago(age))),
                json!({ "topic": root, "resume": session.id }),
            )
        }));
        let card = content::card(elements);
        let words: Vec<String> = sessions
            .iter()
            .map(|s| format!("- `//resume {}`", s.id))
            .collect();
        post_card(
            &self.feishu,
            root,
            &card,
            &words.join("\n"),
            &uuid(root, "resume", 0),
        )
        .await
        .map(drop)
    }

    /// Carries on `session_id` in the topic: its earlier conversation goes
    /// into one card, and what it does next shows as usual. Refused while
    /// the session is open in a Claude Code the bridge can't reach, where a
    /// second one would write the same log. A session another topic has
    /// moves here, once nothing else stands in the way, and that topic is
    /// left alone from then on: a session shows in one topic.
    async fn bind(&self, root: &str, message_id: Option<&str>, session_id: &str) -> Result<()> {
        let Some(topic) = self.topic(root) else {
            return Ok(());
        };
        let session_id = session_id.to_lowercase();
        let decline = async |why: &str| match message_id {
            Some(message_id) => self.refuse(root, message_id, why).await,
            None => self.say(root, why).await,
        };
        if topic.session_id == session_id {
            return Ok(());
        }
        if self.begun(&topic).await? {
            return decline("Only a new topic can carry on an earlier session.").await;
        }
        let Some(log) = self.claude.log(&session_id) else {
            return decline(&format!("No session `{session_id}`.")).await;
        };
        let Some(cwd) = claude_home::session_cwd(&log).filter(|cwd| Path::new(cwd).is_dir()) else {
            return decline(
                "That session's folder is gone, and Claude Code resumes a session only there.",
            )
            .await;
        };
        let live = self.live_agent(&session_id).await?;
        if live.is_none()
            && let Some(open) = self
                .claude
                .open_sessions()
                .into_iter()
                .find(|o| o.session_id == session_id)
        {
            let name = open.name.map(|n| format!("`{n}`, ")).unwrap_or_default();
            return decline(&format!(
                "That session is open in another Claude Code ({name}pid {}); quit it there first.",
                open.pid
            ))
            .await;
        }
        // The conversation so far; a turn under way shows live instead.
        let bytes = std::fs::read(&log)?;
        let mut scanner = Scanner::default();
        scanner.feed(&bytes);
        let entries = scanner.snapshot().map(|t| t.entries).unwrap_or_default();
        let working = live
            .as_ref()
            .is_some_and(|(_, a)| a.status == HerdrAgentStatus::Working);
        let upto = history_end(&entries, working);
        let exchanges = Arc::new(render::exchanges(root, &entries[..upto]));
        let card = if exchanges.is_empty() {
            None
        } else {
            let card = render::history_card(root, &exchanges, None);
            let words = render::turn_markdown(&entries[..upto]);
            Some(post_card(&self.feishu, root, &card, &words, &uuid(root, "history", 0)).await?)
        };
        let answered = card.is_some();
        self.histories
            .lock()
            .unwrap()
            .insert(root.to_string(), exchanges);
        self.tails.lock().await.remove(root);
        let adopted = live
            .as_ref()
            .is_some_and(|(session, agent)| *session == self.session && !agent.is_own());
        let (waiting, left) = self.update(|s| {
            let Some(t) = s.topics.get_mut(root) else {
                return (None, Vec::new());
            };
            t.session_id = session_id.clone();
            t.cwd = Some(cwd.clone());
            t.shown = upto;
            t.shown_at = bytes.len() as u64;
            t.caught_up = !working;
            t.reader = *READER;
            t.from_topic.clear();
            t.live = None;
            t.dialog = None;
            t.adopted = adopted;
            t.history = card.map(|sent| HistoryCard {
                message_id: sent.message_id,
                upto: bytes.len() as u64,
                before_turn: working,
                spot: None,
                session: None,
            });
            let waiting = t.waiting.take();
            // The topic that had the session lets go of it in the same
            // step, so the session is never in two.
            let had: Vec<String> = s
                .topics
                .iter()
                .filter(|(other, t)| {
                    *other != root && t.session_id.eq_ignore_ascii_case(&session_id)
                })
                .map(|(other, _)| other.clone())
                .collect();
            let left = had
                .into_iter()
                .filter_map(|other| {
                    let topic = s.topics.remove(&other)?;
                    s.released.insert(other.clone());
                    Some((other, topic))
                })
                .collect();
            (waiting, left)
        });
        for (other, topic) in left {
            self.leave(&other, topic).await;
        }
        // The card of its conversation so far answers the command. With
        // none to post, the card of its turn under way does.
        if let Some(message_id) = message_id
            && !answered
        {
            self.mark_until_answered(root, message_id).await;
        }
        if let Some(waiting) = waiting
            && let Some(topic) = self.topic(root)
        {
            return self
                .prompt(root, &topic, &waiting.message_id, &waiting.text)
                .await
                .map(drop);
        }
        Ok(())
    }

    /// The topic's session went on in another topic, and this one is no
    /// longer followed. Nothing is said in it and its cards keep what they
    /// show; only what waited on Claude Code is settled, since the dialog
    /// is no longer this topic's to answer and its turn shows on elsewhere:
    /// a dialog's card and a side question's lose their buttons, and the
    /// card of a turn under way stops streaming.
    async fn leave(&self, root: &str, topic: Topic) {
        info!("topic {root} let go of session {}", topic.session_id);
        self.tails.lock().await.remove(root);
        self.histories.lock().unwrap().remove(root);
        self.workers.lock().unwrap().remove(root);
        let asked = topic
            .dialog_card
            .map(|card| (card.message_id, card.text))
            .into_iter()
            .chain(topic.side_card.map(|card| (card.message_id, card.text)));
        for (message_id, text) in asked {
            if let Err(error) = self
                .feishu
                .patch(&message_id, &closed_dialog_card(&text))
                .await
            {
                warn!("taking the buttons off a card in {root}: {error:#}");
            }
        }
        if let Some(live) = topic.live
            && let Some(card_id) = live.cards.first().and_then(|card| card.card_id.as_ref())
        {
            let config = json!({ "streaming_mode": false });
            if let Err(error) = self
                .feishu
                .card_settings(card_id, &config, live.sequence + 1)
                .await
            {
                warn!("ending a card's streaming in {root}: {error:#}");
            }
        }
    }

    /// A history card's button: the card shows that exchange and page, or folds.
    async fn page(&self, root: &str, spot: Option<render::Spot>) -> Result<()> {
        let Some(topic) = self.topic(root) else {
            return Ok(());
        };
        let Some(history) = topic.history.clone() else {
            return Ok(());
        };
        let exchanges = self.history_of(root, &topic, &history)?;
        let card = render::history_card(root, &exchanges, spot);
        self.feishu.patch(&history.message_id, &card).await?;
        self.update(|s| {
            if let Some(h) = s.topics.get_mut(root).and_then(|t| t.history.as_mut()) {
                h.spot = spot;
            }
        });
        Ok(())
    }

    /// The topic's earlier conversation, read again from its log after a
    /// restart.
    fn history_of(
        &self,
        root: &str,
        topic: &Topic,
        history: &HistoryCard,
    ) -> Result<Arc<Vec<render::Exchange>>> {
        if let Some(cached) = self.histories.lock().unwrap().get(root) {
            return Ok(cached.clone());
        }
        use std::io::Read;
        let session_id = history.session.as_deref().unwrap_or(&topic.session_id);
        let log = self
            .claude
            .log(session_id)
            .ok_or_else(|| anyhow!("the log of {session_id} is gone"))?;
        let mut bytes = Vec::new();
        std::fs::File::open(log)?
            .take(history.upto)
            .read_to_end(&mut bytes)?;
        let mut scanner = Scanner::default();
        scanner.feed(&bytes);
        let entries = scanner.snapshot().map(|t| t.entries).unwrap_or_default();
        let upto = history_end(&entries, history.before_turn);
        let exchanges = Arc::new(render::exchanges(root, &entries[..upto]));
        self.histories
            .lock()
            .unwrap()
            .insert(root.to_string(), exchanges.clone());
        Ok(exchanges)
    }

    /// `//dir`: the folder new sessions in the group start in, this topic's
    /// too while its session has not started. A session that has started
    /// stays where it is: Claude Code resumes it only from its own folder.
    async fn dir(&self, root: &str, topic: &Topic, message_id: &str, path: &str) -> Result<()> {
        let folder = match crate::config::folder(path) {
            Ok(folder) => folder,
            Err(error) => return self.refuse(root, message_id, &format!("{error:#}")).await,
        };
        let begun = self.begun(topic).await?;
        let waiting = self.update(|state| {
            state.groups.insert(
                topic.chat_id.clone(),
                Group {
                    cwd: folder.clone(),
                },
            );
            let t = state.topics.get_mut(root)?;
            if begun {
                return None;
            }
            t.cwd = Some(folder.clone());
            t.waiting.take()
        });
        if let Some(waiting) = waiting
            && let Some(topic) = self.topic(root)
        {
            return self
                .prompt(root, &topic, &waiting.message_id, &waiting.text)
                .await
                .map(drop);
        }
        let said = match &topic.cwd {
            _ if !begun => format!("This topic and new ones run in `{folder}`."),
            Some(cwd) if *cwd == folder => format!("New topics run in `{folder}` too."),
            cwd => format!(
                "New topics run in `{folder}`; this session stays in `{}`.",
                cwd.as_deref().unwrap_or("its folder")
            ),
        };
        self.say(root, &said).await
    }

    /// Whether the topic's session has started: it has a log, or a tab.
    async fn begun(&self, topic: &Topic) -> Result<bool> {
        Ok(self.claude.log(&topic.session_id).is_some()
            || self.live_agent(&topic.session_id).await?.is_some())
    }

    fn folder_question(&self) -> String {
        let folders = self.claude.recent_folders(8);
        let mut text = String::from(
            "Which folder should Claude Code work in? Answer here with `//dir /path/to/project`; \
             new topics in this group will start there too.",
        );
        if !folders.is_empty() {
            text.push_str("\n\nFolders Claude Code worked in lately:");
            for folder in folders {
                text.push_str(&format!("\n- `//dir {}`", folder.path.display()));
            }
        }
        text
    }

    /// A message for the topic's session: to its live agent, or to the
    /// session started in a new tab (resumed, once it has a log). Says
    /// whether it went; when it did not, the topic was told why.
    async fn prompt(
        &self,
        root: &str,
        topic: &Topic,
        message_id: &str,
        text: &str,
    ) -> Result<bool> {
        let Some(cwd) = topic.cwd.clone() else {
            bail!("topic {root} has no folder");
        };
        let reaction = self.react(message_id, mark::ON_ITS_WAY).await;
        let transcript = self.transcript(root).await;
        let live = self.live_agent(&topic.session_id).await?;
        let resume = self.claude.log(&topic.session_id).is_some();
        // On its way either way: typed into the running agent, or the first
        // message of the one starting, which may log it before Herdr says
        // it started.
        self.update(|s| {
            if let Some(t) = s.topics.get_mut(root) {
                t.outbox
                    .add(message_id, text, Sending::Sending, transcript.as_ref());
                if let Some(m) = t.outbox.get_mut(message_id) {
                    m.reaction_id = reaction.clone();
                }
            }
        });
        let result = match live {
            Some((session, agent)) => self.type_in(&session, &agent, text).await,
            // Open in a Claude Code the bridge can't reach (one outside
            // Herdr, or not in front in its pane): a second one would write
            // the same log.
            None if let Some(open) = resume
                .then(|| self.claude.open_sessions())
                .into_iter()
                .flatten()
                .find(|o| o.session_id.eq_ignore_ascii_case(&topic.session_id)) =>
            {
                let name = open.name.map(|n| format!("`{n}`, ")).unwrap_or_default();
                Err(anyhow!(
                    "this session is open in another Claude Code ({name}pid {}); quit it there first",
                    open.pid
                ))
            }
            None => {
                // Herdr refuses a start argument with a line break ("cannot
                // be encoded safely for the target shell"; Herdr 0.9.5): such
                // a message is typed in once Claude Code is ready, as one to
                // a running session is.
                let typed = text.contains('\n');
                let first = if typed { "" } else { text };
                // The tab is named after the owner's words, not a quote.
                let label = text
                    .rsplit_once("\n\n")
                    .filter(|_| text.starts_with('>'))
                    .map_or(text, |(_, words)| words);
                match self
                    .launch(&cwd, label, &topic.session_id, resume, first)
                    .await
                {
                    Ok(agent) => {
                        self.update(|s| {
                            if let Some(t) = s.topics.get_mut(root) {
                                t.pane = Some(agent.pane_id.clone());
                            }
                        });
                        if typed {
                            self.type_in(&self.session, &agent, text).await
                        } else {
                            Ok(())
                        }
                    }
                    Err(error) => Err(error.context("Claude Code did not start")),
                }
            }
        };
        match result {
            Ok(()) => {
                self.update(|s| {
                    if let Some(t) = s.topics.get_mut(root) {
                        t.outbox.set_state(message_id, Sending::Sent);
                    }
                });
                Ok(true)
            }
            Err(error) => {
                self.update(|s| {
                    if let Some(t) = s.topics.get_mut(root) {
                        t.outbox.remove(message_id);
                    }
                });
                self.unmark(message_id, reaction.as_deref()).await;
                self.refuse(root, message_id, &format!("Not sent: {error:#}"))
                    .await
                    .map(|()| false)
            }
        }
    }

    async fn stop(&self, root: &str, message_id: &str) -> Result<()> {
        let Some(topic) = self.topic(root) else {
            return self
                .refuse(root, message_id, "Nothing is running here.")
                .await;
        };
        match self.live_agent(&topic.session_id).await? {
            Some((session, agent))
                if matches!(
                    agent.status,
                    HerdrAgentStatus::Working | HerdrAgentStatus::Blocked
                ) =>
            {
                // Claude Code's Esc stops the turn from the session's own box
                // only, and one of its agents while the desk looks at that.
                let herdr = self.herdr(&session);
                let way = ClaudeScreens::way_to_stop;
                let there = self.lead_back(&herdr, &agent, way).await.is_some();
                if !there || !ClaudeScreens::esc_stops(&herdr.screen(&agent, false).await?) {
                    let why = "Nothing was stopped: a subagent, a menu or a panel is still open in the terminal. Go back to the main session there, then press Esc.";
                    return self.refuse(root, message_id, why).await;
                }
                herdr.send_keys(agent.target(), &["esc"]).await?;
                // Nothing is posted for it: the turn's card answers, as it
                // changes to show the turn stopped.
                self.mark_until_answered(root, message_id).await;
                Ok(())
            }
            Some(_) => {
                self.refuse(
                    root,
                    message_id,
                    "Claude Code is not doing anything to stop.",
                )
                .await
            }
            None => {
                self.refuse(root, message_id, "No tab is open for this session.")
                    .await
            }
        }
    }

    /// A dialog button: its keys, if the dialog is still the one it was for.
    async fn answer(&self, root: &str, keys: &str, fingerprint: &str) -> Result<()> {
        let Some(topic) = self.topic(root) else {
            return Ok(());
        };
        // A button on a dialog no longer on screen presses nothing; its card
        // loses its buttons, as the terminal no longer shows the dialog.
        let Some((session, agent)) = self.live_agent(&topic.session_id).await? else {
            self.close_dialog(root).await;
            return Ok(());
        };
        let dialog = self.dialog_on_screen(&session, &agent).await?;
        if dialog.is_none_or(|d| dialog_fingerprint(&d) != fingerprint) {
            if topic.dialog.as_deref() == Some(fingerprint) {
                self.close_dialog(root).await;
            }
            return Ok(());
        }
        let keys: Vec<&str> = keys.split_whitespace().collect();
        self.herdr(&session)
            .send_keys(agent.target(), &keys)
            .await?;
        // Answered, not just moved through: a second tap can't press again.
        if keys.iter().any(|key| !matches!(*key, "up" | "down")) {
            self.close_dialog(root).await;
        }
        Ok(())
    }

    /// A side-question card's button: its keys, if the `/btw` panel on
    /// screen is still the one the card shows. The next sweep follows what
    /// the keys did to the panel.
    async fn side_keys(&self, root: &str, keys: &str, fingerprint: &str) -> Result<()> {
        let Some(topic) = self.topic(root) else {
            return Ok(());
        };
        let Some((session, agent)) = self.live_agent(&topic.session_id).await? else {
            self.show_side(root, None).await;
            return Ok(());
        };
        let herdr = self.herdr(&session);
        let screen = herdr.screen(&agent, false).await?;
        let side = ClaudeScreens::side_question(&screen);
        if side
            .as_ref()
            .is_none_or(|s| dialog_fingerprint(&s.question) != fingerprint)
        {
            return Ok(());
        }
        let keys: Vec<&str> = keys.split_whitespace().collect();
        herdr.send_keys(agent.target(), &keys).await
    }

    /// What Claude Code shows in its box's place takes every key while it
    /// is up, and a message typed then is lost: the `/btw` panel, a menu or
    /// a panel left open (`/model`, `/config`), the detailed transcript, the
    /// list of sessions. One typed while the desk looks at one of the
    /// session's agents goes to that agent. So the way leads back first, as
    /// at the desk, a step of `way` at a time. How many it took; None when
    /// one is left.
    async fn lead_back(
        &self,
        herdr: &Herdr<H>,
        agent: &HerdrAgent,
        way: impl Fn(&str) -> Option<ClaudeWayBack>,
    ) -> Option<usize> {
        // A screen that can't be read shows no step.
        let look = || async {
            let screen = herdr.screen(agent, false).await.unwrap_or_default();
            (way(&screen), screen)
        };
        let (mut step, mut screen) = look().await;
        // `/config` goes back a step at a time, and so does the way from an
        // agent, over the rows under the box.
        for taken in 0..8 {
            let Some(now) = &step else {
                return Some(taken);
            };
            if let Err(error) = herdr.send_keys(agent.target(), &as_strs(&now.keys)).await {
                warn!("leading {} back: {error:#}", agent.pane_id);
                return None;
            }
            // With the panel gone, another Esc would stop the turn: the next
            // one goes only once this one has done something.
            let pressed = tokio::time::Instant::now();
            loop {
                tokio::time::sleep(Duration::from_millis(120)).await;
                let (after, shows) = look().await;
                let waited = pressed.elapsed();
                if after.as_ref() != Some(now)
                    || waited >= ClaudeWayBack::REDRAW && now.goes_again(&screen, &shows)
                {
                    (step, screen) = (after, shows);
                    break;
                }
                if waited >= ClaudeWayBack::GIVES_UP {
                    return None;
                }
            }
        }
        step.is_none().then_some(8)
    }

    /// Types a message into an agent at its prompt and presses Return,
    /// never while a dialog is up: Return would answer it, and the bridge
    /// never answers a dialog on its own.
    async fn type_in(&self, session: &str, agent: &HerdrAgent, text: &str) -> Result<()> {
        let herdr = self.herdr(session);
        let led = self.lead_back(&herdr, agent, ClaudeScreens::way_back).await;
        let mut now = agent.clone();
        // Claude Code calls itself waiting once its work in the background
        // reports back behind a panel, until that is closed.
        if led.is_some_and(|steps| steps > 0) {
            for _ in 0..10 {
                now = herdr.agent(agent.target()).await?;
                if now.status != HerdrAgentStatus::Blocked {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(150)).await;
            }
        }
        if now.status == HerdrAgentStatus::Blocked
            || led.is_none()
            || self.dialog_on_screen(session, &now).await?.is_some()
        {
            bail!("Claude Code is waiting at a dialog; answer it, then send the message again.");
        }
        if ClaudeScreens::shows_agent(&herdr.screen(agent, false).await?) {
            bail!(
                "Not sent: the terminal shows a subagent. Press the down arrow there, pick main and press Enter, then send the message again."
            );
        }
        self.empty_input_box(&herdr, &now).await?;
        let typed = ClaudeInputBox::submittable(text);
        herdr.prompt(agent.target(), &typed).await?;
        self.see_it_taken(&herdr, agent, &typed).await
    }

    /// Herdr types the message and presses Return, and Claude Code takes it
    /// out of its box. Once, a session Claude Code had only just started
    /// (2.1.330, a two-line first message) left it there, and with no log
    /// yet, nothing showed it never went. While the box still shows the
    /// message, Return is pressed again; never when the screen shows no box
    /// (a dialog or a menu over it) or Herdr calls the agent blocked.
    async fn see_it_taken(&self, herdr: &Herdr<H>, agent: &HerdrAgent, typed: &str) -> Result<()> {
        let left = || async {
            herdr
                .screen(agent, true)
                .await
                .ok()
                .and_then(|s| ClaudeInputBox::parse(&s))
                .is_some_and(|b| !b.is_empty() && b.shows(typed))
        };
        for press in 0..=EXTRA_RETURNS {
            if press > 0 {
                if herdr.agent(agent.target()).await?.status == HerdrAgentStatus::Blocked {
                    return Ok(());
                }
                herdr.send_keys(agent.target(), &["enter"]).await?;
            }
            let mut still = left().await;
            for _ in 0..8 {
                if !still {
                    return Ok(());
                }
                tokio::time::sleep(Duration::from_millis(150)).await;
                still = left().await;
            }
        }
        bail!("Claude Code kept the message in its input box; press Return in the terminal")
    }

    /// The dialog the agent waits on, if its screen shows one: Herdr says
    /// it is blocked, or the screen shows a list of choices and no input
    /// box. Herdr does not see every dialog: Claude Code's questions at
    /// startup (the Chrome extension, say) leave it reporting "idle".
    async fn dialog_on_screen(&self, session: &str, agent: &HerdrAgent) -> Result<Option<String>> {
        let screen = self.herdr(session).screen(agent, false).await?;
        // The `/btw` panel has no input box either, and the prompts over it
        // start with `❯`: it has a card of its own (`show_side`).
        if ClaudeScreens::side_question(&screen).is_some() {
            return Ok(None);
        }
        let dialog = AgentScreenText::dialog(&screen, DIALOG_MAX_LINES);
        if dialog.trim().is_empty() {
            return Ok(None);
        }
        let shows = agent.status == HerdrAgentStatus::Blocked
            || ClaudeScreens::front(&screen) == Some(ClaudeScreensFront::Asks)
            || (ClaudeInputBox::parse(&screen).is_none() && has_a_cursor(&dialog));
        Ok(shows.then_some(dialog))
    }

    // ---- Herdr -----------------------------------------------------------

    /// The agent running `session_id`, in any running Herdr session (the
    /// desk's too), so a session never runs twice.
    async fn live_agent(&self, session_id: &str) -> Result<Option<(String, HerdrAgent)>> {
        let agents = self.agents(false).await?;
        if let Some(found) = agents.iter().find(|(_, agent)| runs(agent, session_id)) {
            return Ok(Some(found.clone()));
        }
        let open = self.claude.open_sessions();
        Ok(self.desk_agent(&agents, &open, session_id).await)
    }

    /// The desk tab running `session_id` when Herdr knows no session for it:
    /// no hook reported one, and the bridge did not start the tab. Claude
    /// Code's record of its processes says which process has the session
    /// open, and that process's environment names the pane it was started
    /// in. Herdr must then say that this process is the one in front in that
    /// pane, so nothing is typed into a pane that has moved, or at a shell
    /// while Claude Code is suspended. Anything less, and two processes
    /// with the one session, tie nothing: the session stays out of reach.
    ///
    /// Read each time and kept nowhere, because `/clear` at the desk gives
    /// the pane another session.
    async fn desk_agent(
        &self,
        agents: &[(String, HerdrAgent)],
        open: &[OpenSession],
        session_id: &str,
    ) -> Option<(String, HerdrAgent)> {
        let mut found = None;
        for process in open
            .iter()
            .filter(|o| o.session_id.eq_ignore_ascii_case(session_id))
        {
            let Some(pane) = &process.pane else {
                continue;
            };
            let unknown = agents.iter().filter(|(session, agent)| {
                agent.pane_id == pane.pane_id
                    && pane.session.as_ref().is_none_or(|s| s == session)
                    && agent.is_claude()
                    && agent.session_id.is_none()
                    && !agent.is_own()
            });
            for (session, agent) in unknown {
                match self.herdr(session).foreground_pid(&agent.pane_id).await {
                    Ok(Some(pid)) if pid == process.pid => {
                        if found.is_some() {
                            return None;
                        }
                        found = Some((session.clone(), agent.running(&process.session_id)));
                    }
                    Ok(_) => {}
                    Err(error) => debug!("what runs in {}: {error:#}", agent.pane_id),
                }
            }
        }
        found
    }

    async fn all_agents(&self) -> Result<Vec<(String, HerdrAgent)>> {
        herdr::all_agents(&self.host).await
    }

    /// Herdr's agents, with what Herdr can't see without Claude Code's hook
    /// put right, as the apps do (`AgentRemote::follow_clears`): a tab a
    /// `/clear`, `/new` or `/resume` moved on runs the session its logs say,
    /// and Herdr is told. A tab whose new session nothing names runs no
    /// known session until Herdr names one, and loses its name, which would
    /// tie it to the session it left (`runs`). The logs are read at most
    /// every 20 s, unless `force`d.
    async fn agents(&self, force: bool) -> Result<Vec<(String, HerdrAgent)>> {
        let listed = self.all_agents().await?;
        let host = self.host.clone();
        let home = AgentHome {
            kind: AgentKind::Claude,
            path: self.claude.root().to_string_lossy().into_owned(),
            binary_installed: true,
        };
        tokio::task::spawn_blocking(move || followed(host, &home, listed, force))
            .await
            .context("following the tabs' sessions")
    }

    /// Carries each topic on into the session a `/clear` (or `/new`,
    /// `/reset`) began from its own, typed in the topic or at the desk: the
    /// tab runs that one now. The session a topic shows stays in it, and a
    /// session goes to the topic of the nearest one it was begun from.
    async fn follow_clears(&self, agents: &[(String, HerdrAgent)]) {
        let topics = self.state.lock().unwrap().topics.clone();
        let by_session: HashMap<String, &String> = topics
            .iter()
            .map(|(root, t)| (t.session_id.to_lowercase(), root))
            .collect();
        let mut carried: Vec<&String> = Vec::new();
        for (_, agent) in agents {
            let Some(id) = agent.session_id.as_deref().map(str::to_lowercase) else {
                continue;
            };
            if !agent.is_claude() || by_session.contains_key(&id) {
                continue;
            }
            let Some(root) = self
                .cleared_from(&id)
                .iter()
                .find_map(|parent| by_session.get(parent).copied())
            else {
                continue;
            };
            // Still running in some tab: this one did not go on from it.
            if carried.contains(&root)
                || agents
                    .iter()
                    .any(|(_, a)| runs(a, &topics[root].session_id))
            {
                continue;
            }
            carried.push(root);
            self.carry_on(root, &id).await;
        }
    }

    /// The sessions `session_id` was begun from by `/clear`, the nearest
    /// first.
    fn cleared_from(&self, session_id: &str) -> Vec<String> {
        let mut chain: Vec<String> = Vec::new();
        let mut at = session_id.to_string();
        while chain.len() < 8 {
            let Some(parent) = self.cleared_parent(&at) else {
                break;
            };
            if parent == session_id || chain.contains(&parent) {
                break;
            }
            chain.push(parent.clone());
            at = parent;
        }
        chain
    }

    /// The session a `/clear` began `session_id` from, kept once its log
    /// says for good.
    fn cleared_parent(&self, session_id: &str) -> Option<String> {
        if let Some(known) = self.parents.lock().unwrap().get(session_id) {
            return known.clone();
        }
        let (parent, settled) = claude_home::cleared_parent(&self.claude.log(session_id)?);
        if settled {
            self.parents
                .lock()
                .unwrap()
                .insert(session_id.to_string(), parent.clone());
        }
        parent
    }

    /// The topic shows `session_id` from now on, from its first line, and
    /// types into it. Its cards from before keep showing the session they
    /// showed. The command that began it arrived; its first line is that
    /// command, not posted again when it came from the topic.
    async fn carry_on(&self, root: &str, session_id: &str) {
        info!("topic {root} went on to session {session_id}");
        self.tails.lock().await.remove(root);
        let unmark = self.update(|s| {
            let Some(t) = s.topics.get_mut(root) else {
                return Vec::new();
            };
            let left = std::mem::replace(&mut t.session_id, session_id.to_string());
            t.moves += 1;
            for card in &mut t.turn_cards {
                card.session.get_or_insert_with(|| left.clone());
            }
            if let Some(history) = &mut t.history {
                history.session.get_or_insert_with(|| left.clone());
            }
            let commands = t.outbox.moved_on();
            t.from_topic = if commands.is_empty() {
                BTreeSet::new()
            } else {
                BTreeSet::from([0])
            };
            t.shown = 0;
            t.shown_at = 0;
            t.caught_up = false;
            t.reader = *READER;
            t.live = None;
            t.dialog = None;
            commands
                .into_iter()
                .map(|m| (m.message_id, m.reaction_id))
                .chain(
                    std::mem::take(&mut t.marks)
                        .into_iter()
                        .map(|m| (m.message_id, Some(m.reaction_id))),
                )
                .collect::<Vec<_>>()
        });
        for (message_id, reaction) in unmark {
            self.unmark(&message_id, reaction.as_deref()).await;
        }
    }

    /// The id of a post made at a place in the topic's log (see
    /// `Topic::moves`).
    fn placed_id(&self, root: &str, what: &str) -> String {
        let moves = self
            .state
            .lock()
            .unwrap()
            .topics
            .get(root)
            .map_or(0, |t| t.moves);
        match moves {
            0 => uuid(root, what, 0),
            n => uuid(root, &format!("{what}~{n}"), 0),
        }
    }

    async fn ensure_server(&self) -> Result<()> {
        let herdr = self.herdr(&self.session);
        if herdr.running().await? {
            return Ok(());
        }
        info!("starting Herdr session {}", self.session);
        herdr.start_server(self.systemd).await?;
        for _ in 0..30 {
            if herdr.running().await? {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        bail!("Herdr session {} did not start", self.session)
    }

    /// Opens a tab in the group's workspace and starts Claude Code there:
    /// a new session with this id, or the session resumed. `prompt` goes in
    /// as its first message.
    async fn launch(
        &self,
        cwd: &str,
        label: &str,
        session_id: &str,
        resume: bool,
        prompt: &str,
    ) -> Result<HerdrAgent> {
        self.ensure_server().await?;
        let herdr = self.herdr(&self.session);
        let workspace = Path::new(cwd)
            .file_name()
            .map_or_else(|| cwd.to_string(), |n| n.to_string_lossy().into_owned());
        let label: String = label
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(24)
            .collect();
        let pane = match herdr
            .workspaces()
            .await?
            .into_iter()
            .find(|w| w.label == workspace)
        {
            Some(existing) => herdr.create_pane(Some(&existing.id), cwd, &label).await?,
            None => herdr.create_pane(None, cwd, &workspace).await?,
        };
        let mut arguments = if resume {
            herdr::claude_arguments(None, Some(session_id), &self.start)
        } else {
            herdr::claude_arguments(Some(session_id), None, &self.start)
        };
        if !prompt.is_empty() {
            // Claude Code reads a leading dash as an option.
            arguments.push(if prompt.starts_with('-') {
                format!(" {prompt}")
            } else {
                prompt.to_string()
            });
        }
        let mut name = HerdrCLI::agent_name(session_id);
        // The tab the session ran in keeps its name after a /clear typed
        // there and runs the new session now; Herdr would refuse the name.
        if herdr.agents().await.is_ok_and(|agents| {
            agents
                .iter()
                .any(|a| a.name.as_deref() == Some(name.as_str()) && a.session_id.is_some())
        }) {
            name = HerdrCLI::agent_name(&uuid::Uuid::new_v4().to_string());
        }
        let mut last = None;
        // A new pane's shell needs a moment to reach its prompt.
        for attempt in 0..4 {
            if attempt > 0 {
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
            match herdr.start_claude(&name, &pane, &arguments, 60_000).await {
                Ok(agent) => return self.started(&herdr, agent, session_id, &pane).await,
                Err(error) => last = Some(error),
            }
            // Claude Code is running even when Herdr's start gave up: given
            // the first message, it works at once and is not "ready" within
            // the wait. Its tab must never be closed under it.
            if let Some(agent) = claude_in(&herdr, &pane).await {
                return self.started(&herdr, agent, session_id, &pane).await;
            }
        }
        // A start reported as failed may still have gone through, in this
        // pane; an agent elsewhere holding the name is not this one.
        if let Ok(agent) = herdr.agent(&name).await
            && agent.pane_id == pane
        {
            return self.started(&herdr, agent, session_id, &pane).await;
        }
        if let Some(agent) = claude_in(&herdr, &pane).await {
            return self.started(&herdr, agent, session_id, &pane).await;
        }
        let screen = herdr.pane_screen(&pane).await.unwrap_or_default();
        let _ = herdr.close_pane(&pane).await;
        let said: Vec<&str> = screen
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect();
        let tail = said[said.len().saturating_sub(6)..].join("\n");
        let error = last.unwrap_or_else(|| anyhow!("Herdr did not start Claude Code"));
        if tail.is_empty() {
            Err(error)
        } else {
            Err(error.context(format!("the tab said:\n{tail}")))
        }
    }

    /// Without Herdr's hook, Herdr cannot tell which log the pane writes;
    /// the bridge chose the id, so it says so itself. Claude Code is running
    /// by now, so only a pane running some other session counts as a failed
    /// start, and that pane is closed: nothing is left running unseen.
    async fn started(
        &self,
        herdr: &Herdr<H>,
        agent: HerdrAgent,
        session_id: &str,
        pane: &str,
    ) -> Result<HerdrAgent> {
        if let Some(id) = &agent.session_id
            && !id.eq_ignore_ascii_case(session_id)
        {
            let _ = herdr.close_pane(pane).await;
            bail!("Herdr returned the agent of session {id}, not {session_id}");
        }
        if agent.session_id.is_none()
            && let Err(error) = herdr.report_session(&agent.pane_id, session_id).await
        {
            // The agent's name still ties the tab to the session (`runs`).
            warn!("telling Herdr the session of {}: {error:#}", agent.pane_id);
        }
        Ok(agent)
    }

    /// Herdr types after whatever the input box holds: text typed at the
    /// desk, or the message Claude Code puts back when it is stopped. The
    /// box is emptied first, so only the new message goes. As the apps do.
    async fn empty_input_box(&self, herdr: &Herdr<H>, agent: &HerdrAgent) -> Result<()> {
        if agent.status == HerdrAgentStatus::Blocked {
            return Ok(());
        }
        let read = || async {
            herdr
                .screen(agent, true)
                .await
                .ok()
                .and_then(|s| ClaudeInputBox::parse(&s))
        };
        let Some(mut input) = read().await.filter(|b| !b.is_empty()) else {
            return Ok(());
        };
        // Keys must never land on a dialog that came up since the last look.
        if herdr.agent(agent.target()).await?.status == HerdrAgentStatus::Blocked {
            return Ok(());
        }
        let held =
            "Claude Code's input box holds text that would not clear; clear it in the terminal";
        // On a row under the box, that would take the keys.
        let way_up = ClaudeScreens::way_up;
        if self.lead_back(herdr, agent, way_up).await.is_none() {
            bail!(held);
        }
        for attempt in 0..3 {
            let keys = if attempt > 0 {
                input.clearing_keys_again()
            } else {
                input.clearing_keys()
            };
            herdr.send_keys(agent.target(), &as_strs(&keys)).await?;
            let mut after = None;
            for _ in 0..5 {
                tokio::time::sleep(Duration::from_millis(120)).await;
                after = read().await;
                if after.as_ref() != Some(&input) {
                    break;
                }
            }
            match after {
                Some(next) if !next.is_empty() => input = next,
                _ => return Ok(()),
            }
        }
        bail!(held)
    }

    // ---- Feishu ----------------------------------------------------------

    async fn say(&self, root: &str, markdown: &str) -> Result<()> {
        let id = uuid::Uuid::new_v4().simple().to_string();
        // The first reply is what makes the @-mention a topic; `Threads`
        // notes the topic's thread.
        post_markdown(&self.feishu, root, markdown, &id).await?;
        self.update(|_| ());
        Ok(())
    }

    /// A message that did not reach the agent: a cross under it, and why.
    async fn refuse(&self, root: &str, message_id: &str, why: &str) -> Result<()> {
        self.react(message_id, mark::FAILED).await;
        self.say(root, why).await
    }

    async fn react(&self, message_id: &str, emoji: &str) -> Option<String> {
        match self.feishu.react(message_id, emoji).await {
            Ok(id) => Some(id),
            Err(error) => {
                warn!("marking {message_id}: {error:#}");
                None
            }
        }
    }

    async fn unmark(&self, message_id: &str, reaction: Option<&str>) {
        if let Some(reaction) = reaction
            && let Err(error) = self.feishu.unreact(message_id, reaction).await
        {
            warn!("unmarking {message_id}: {error:#}");
        }
    }

    /// Marks a command that is answered by no message of its own as heard,
    /// until the next card stands in the topic or nothing runs there.
    async fn mark_until_answered(&self, root: &str, message_id: &str) {
        let Some(reaction_id) = self.react(message_id, mark::ON_ITS_WAY).await else {
            return;
        };
        let mark = Mark {
            message_id: message_id.to_string(),
            reaction_id,
            turn: None,
            idle_looks: 0,
        };
        self.update(|s| {
            if let Some(t) = s.topics.get_mut(root) {
                t.marks.push(mark);
            }
        });
    }

    /// Takes the "on it" marks off the messages that are answered now, and
    /// keeps the rest for a later look. `standing` is the ordinal of the
    /// latest turn a card shows: a message is answered once its own turn's
    /// card stands. One with no card to come loses its mark after a few
    /// looks that find the agent in no turn (`in_turn` false). Not at the
    /// first: Claude Code may log a message before Herdr lists it as
    /// working.
    async fn settle_marks(&self, root: &str, standing: Option<usize>, in_turn: bool) {
        let waiting = self
            .state
            .lock()
            .unwrap()
            .topics
            .get(root)
            .is_some_and(|t| !t.marks.is_empty());
        if !waiting {
            return;
        }
        let done = self.update(|s| {
            let Some(t) = s.topics.get_mut(root) else {
                return Vec::new();
            };
            let mut done = Vec::new();
            let mut kept = Vec::new();
            for mut mark in std::mem::take(&mut t.marks) {
                let answered = match mark.turn {
                    Some(turn) => standing.is_some_and(|shown| shown >= turn),
                    None => standing.is_some(),
                };
                mark.idle_looks = if in_turn { 0 } else { mark.idle_looks + 1 };
                if answered || mark.idle_looks >= MARK_IDLE_LOOKS {
                    done.push(mark);
                } else {
                    kept.push(mark);
                }
            }
            t.marks = kept;
            done
        });
        for mark in done {
            self.unmark(&mark.message_id, Some(&mark.reaction_id)).await;
        }
    }

    // ---- The logs --------------------------------------------------------

    /// The topic's log as it stands now, read up to its end.
    async fn transcript(&self, root: &str) -> Option<Transcript> {
        let session_id = self.topic(root)?.session_id;
        let mut tails = self.tails.lock().await;
        let tail = self.tail(&mut tails, root, &session_id)?;
        if let Err(error) = read_more(tail) {
            warn!("reading the log of {root}: {error:#}");
        }
        tail.scanner.snapshot()
    }

    /// The topic's tail, while its log exists: Claude Code deletes logs
    /// older than its `cleanupPeriodDays`, the ones followed here included.
    fn tail<'t>(
        &self,
        tails: &'t mut HashMap<String, Tail>,
        root: &str,
        session_id: &str,
    ) -> Option<&'t mut Tail> {
        if tails.get(root).is_some_and(|tail| !tail.path.is_file()) {
            tails.remove(root);
        }
        if !tails.contains_key(root) {
            let path = self.claude.log(session_id)?;
            tails.insert(
                root.into(),
                Tail {
                    path,
                    offset: 0,
                    scanner: Scanner::default(),
                    status: None,
                },
            );
        }
        tails.get_mut(root)
    }

    /// Looks over every topic's log and tab once.
    pub async fn sweep(&self) -> Result<()> {
        // A message that moves the session on (`/new`, `/resume`) is
        // followed at once; one typed at the desk within 20 s.
        let force = self
            .state
            .lock()
            .unwrap()
            .topics
            .values()
            .any(|t| t.outbox.messages.iter().any(|m| moves_on(&m.text)));
        let agents = self.agents(force).await?;
        self.follow_clears(&agents).await;
        // A session in a tab neither Herdr nor the bridge can tie to it (a
        // desk tab outside Herdr, say): Claude Code's own record says
        // whether it is in a turn.
        let open = self.claude.open_sessions();
        let topics: Vec<(String, Topic)> = self
            .state
            .lock()
            .unwrap()
            .topics
            .clone()
            .into_iter()
            .collect();
        for (root, topic) in topics {
            // Its session went on in another topic since the look began.
            if !self.state.lock().unwrap().topics.contains_key(&root) {
                continue;
            }
            let desk;
            let agent = match agents.iter().find(|(_, a)| runs(a, &topic.session_id)) {
                Some(agent) => Some(agent),
                None => {
                    desk = self.desk_agent(&agents, &open, &topic.session_id).await;
                    desk.as_ref()
                }
            };
            let recorded = open
                .iter()
                .find(|o| o.session_id.eq_ignore_ascii_case(&topic.session_id))
                .map(|o| {
                    if o.busy {
                        HerdrAgentStatus::Working
                    } else {
                        HerdrAgentStatus::Idle
                    }
                });
            if let Err(error) = self.sweep_topic(&root, &topic, agent, recorded).await {
                warn!("topic {root}: {error:#}");
            }
        }
        Ok(())
    }

    async fn sweep_topic(
        &self,
        root: &str,
        topic: &Topic,
        agent: Option<&(String, HerdrAgent)>,
        recorded: Option<HerdrAgentStatus>,
    ) -> Result<()> {
        // Claude Code's `/btw` panel is on its screen only, and Herdr calls
        // the agent working while it is up. Looked for then, while a card
        // shows one, and while a side question waits to land.
        let watch = topic.side_card.is_some()
            || topic
                .outbox
                .messages
                .iter()
                .any(|m| ClaudeScreens::is_side_question(&m.text));
        let screen = match agent {
            Some((session, a))
                if a.status == HerdrAgentStatus::Working
                    || (watch && a.status.accepts_prompt()) =>
            {
                self.herdr(session).screen(a, false).await.ok()
            }
            _ => None,
        };
        let side = screen.as_deref().and_then(ClaudeScreens::side_question);
        self.show_side(root, side.as_ref()).await;
        let on_screen;
        let agent = match (agent, &side, screen.as_deref()) {
            // Only the panel is up: the turn before it ended, and Claude Code
            // waits there as it does at its prompt.
            (Some((session, a)), Some(_), Some(screen))
                if a.status == HerdrAgentStatus::Working
                    && ClaudeScreens::activity(screen).is_none() =>
            {
                on_screen = (session.clone(), a.with_status(HerdrAgentStatus::Idle));
                Some(&on_screen)
            }
            // What Claude Code asks before a switch made during a turn
            // ("Switch model?"), which Herdr sees once the turn is over.
            (Some((session, a)), None, Some(screen))
                if a.status == HerdrAgentStatus::Working
                    && ClaudeScreens::front(screen) == Some(ClaudeScreensFront::Asks) =>
            {
                on_screen = (session.clone(), a.with_status(HerdrAgentStatus::Blocked));
                Some(&on_screen)
            }
            _ => agent,
        };
        let status = agent.map(|(_, a)| a.status).or(recorded);
        // Read what the log gained.
        let read = {
            let mut tails = self.tails.lock().await;
            match self.tail(&mut tails, root, &topic.session_id) {
                // No log yet: Claude Code may be at a dialog before its first
                // message, such as whether to trust a new folder.
                None => None,
                Some(tail) => {
                    let grew = read_more(tail)?;
                    let moved = tail.status != status;
                    tail.status = status;
                    Some(
                        // A turn under way changes on screen between lines
                        // of its log; its card follows the screen.
                        if !grew
                            && !moved
                            && topic.outbox.is_empty()
                            && status != Some(HerdrAgentStatus::Blocked)
                            && status != Some(HerdrAgentStatus::Working)
                            && topic.live.is_none()
                        {
                            Err(tail.path.clone())
                        } else {
                            Ok((tail.scanner.snapshot(), tail.offset, tail.path.clone()))
                        },
                    )
                }
            }
        };
        // With no card to wait for, a mark stays only while the agent is in
        // a turn.
        let busy = matches!(
            status,
            Some(HerdrAgentStatus::Working | HerdrAgentStatus::Blocked)
        );
        let transcript = match read {
            None if agent.is_none() && !topic.outbox.is_empty() => {
                return self.quit_early(root, topic).await;
            }
            None => {
                if topic.outbox.missed_the_agent() {
                    self.update(|s| {
                        if let Some(t) = s.topics.get_mut(root) {
                            t.outbox.saw_the_agent();
                        }
                    });
                }
                self.settle_marks(root, None, busy).await;
                return self.show_dialog(root, agent, true).await;
            }
            Some(Ok(read)) => read,
            // Nothing new: only the idle check is left. Nothing runs, so
            // no answer is still to come for a mark.
            Some(Err(path)) => {
                self.settle_marks(root, None, false).await;
                return self.close_if_idle(root, topic, agent, &path).await;
            }
        };
        let (Some(transcript), offset, path) = transcript else {
            self.settle_marks(root, None, busy).await;
            return self.show_dialog(root, agent, true).await;
        };
        let idle = status.is_none_or(HerdrAgentStatus::accepts_prompt);
        // The log reads as other entries since the topic counted what it
        // shows (the shared rules changed): count it again.
        let recounted = if topic.reader == *READER {
            None
        } else {
            Some(recount(&path, topic)?)
        };
        // The first look since the bridge started, at a topic it showed
        // before: what the session did meanwhile is Claude Code's to keep,
        // and a session long still shows nothing.
        let quiet = self.behind.lock().unwrap().remove(root).then(|| {
            std::fs::metadata(&path)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|at| at.elapsed().ok())
                .is_some_and(|still| still >= QUIET_AFTER)
        });

        // What landed, and what to post, worked out under the lock.
        let (posts, took_back, live, under_way) = self.update(|state| {
            let Some(topic) = state.topics.get_mut(root) else {
                return Default::default();
            };
            let found = topic.outbox.reconcile(Some(&transcript), idle);
            for (message, ordinal) in &found.landed {
                topic.from_topic.insert(*ordinal);
                // The outbox lets go of the message here, so its mark is
                // kept in the same step: it stays until the message's own
                // turn shows in a card, which says the message arrived.
                if let Some(reaction_id) = &message.reaction_id {
                    topic.marks.push(Mark {
                        message_id: message.message_id.clone(),
                        reaction_id: reaction_id.clone(),
                        turn: Some(ordinal + 1),
                        idle_looks: 0,
                    });
                }
            }
            // One the agent took and never logs (a command of its own) gets
            // no card, and the looks that found the agent idle are behind
            // it: its mark goes on this look.
            for message in &found.lost {
                if let Some(reaction_id) = &message.reaction_id {
                    topic.marks.push(Mark {
                        message_id: message.message_id.clone(),
                        reaction_id: reaction_id.clone(),
                        turn: None,
                        idle_looks: MARK_IDLE_LOOKS - 1,
                    });
                }
            }
            let entries = &transcript.entries;
            if let Some(shown) = recounted {
                topic.shown = shown;
                topic.reader = *READER;
                if let Some(live) = &mut topic.live {
                    // It starts where the recount says the topic stands.
                    live.at = shown;
                }
            }
            let took_back = entries.len() < topic.shown;
            if took_back {
                topic.shown = entries.len();
                let users = entries.iter().filter(|e| e.kind == EntryKind::User).count();
                topic.from_topic.retain(|&ordinal| ordinal < users);
            }
            // A turn goes on through a dialog: it stays in its one card.
            let in_turn = matches!(
                status,
                Some(HerdrAgentStatus::Working | HerdrAgentStatus::Blocked)
            );
            let (mut posts, shown) = pieces(&transcript, topic.shown, &topic.from_topic, !in_turn);
            if let Some(still) = quiet {
                let live_at = topic.live.as_ref().map(|l| l.at);
                posts = latest_only(posts, entries, live_at, still && !in_turn);
            }
            topic.shown = shown;
            topic.shown_at = offset;
            topic.caught_up = shown == entries.len();
            // While the agent works, the turn under way shows live.
            let under_way = in_turn.then(|| {
                let ordinal = entries[..shown]
                    .iter()
                    .filter(|e| e.kind == EntryKind::User)
                    .count();
                (shown, ordinal, entries[shown..].to_vec())
            });
            let live = topic.live.clone();
            (posts, took_back, live, under_way)
        });
        // The latest turn a card shows after this look.
        let mut standing: Option<usize> = None;
        let mut live = live;
        if took_back && let Some(gone) = live.take() {
            // Claude Code took the message back and dropped what it started,
            // as its terminal does.
            self.drop_live(root, &gone).await;
        }
        for piece in posts {
            if let Piece::Turn { ordinal, .. } = &piece {
                standing = standing.max(Some(*ordinal));
            }
            match piece {
                Piece::Turn { at, run, .. } if live.as_ref().is_some_and(|l| l.at == at) => {
                    if let Some(shown) = live.take() {
                        self.finish_live(root, &shown, &run).await;
                    }
                }
                piece => self.post_piece(root, &piece).await,
            }
        }
        let in_turn = under_way.is_some();
        match under_way {
            Some((at, ordinal, run)) => {
                if let Some(stale) = live.take_if(|l| l.at != at) {
                    self.drop_live(root, &stale).await;
                }
                // A dialog the turn stops at shows at the foot of its card,
                // with its buttons; otherwise the working line does.
                let mut working = false;
                let mut step_is_logged = None;
                let mut another_step = false;
                let (tail, words) = match agent {
                    Some((session, agent)) => {
                        let dialog = if agent.status == HerdrAgentStatus::Blocked {
                            self.dialog_on_screen(session, agent).await?
                        } else {
                            None
                        };
                        match dialog {
                            Some(dialog) => {
                                let fingerprint = dialog_fingerprint(&dialog);
                                (dialog_elements(root, &dialog, &fingerprint), vec![dialog])
                            }
                            None => {
                                let (steps, lines, background) =
                                    self.working_lines(session, agent).await;
                                working = !lines.is_empty();
                                let steps = if working { steps } else { Vec::new() };
                                // Steps under way are on the screen before
                                // they are in the log, and calls made together
                                // run side by side. A fetch the log holds is
                                // drawn from the log, on its own line; so is
                                // the log's last other call, the lowest step
                                // that is no fetch, in the screen's words. Any
                                // other step shows from the screen, under them.
                                another_step = !steps.is_empty();
                                let last =
                                    steps.iter().rposition(|step| !render::is_fetch_step(step));
                                let mut tail = Vec::new();
                                let mut words = Vec::new();
                                for (index, step) in steps.into_iter().enumerate() {
                                    if Some(index) == last
                                        && render::is_last_call(
                                            &run,
                                            transcript.call.doing.as_deref(),
                                            &step,
                                        )
                                    {
                                        step_is_logged = Some(step);
                                        continue;
                                    }
                                    if render::is_logged_fetch(&run, &step) {
                                        continue;
                                    }
                                    tail.extend(render::step_tail(&step));
                                    words.push(step.title.clone());
                                    words.extend(step.under.iter().cloned());
                                }
                                tail.extend(render::working_tail(&lines));
                                words.extend(lines);
                                // The work's rows count up for as long as it
                                // runs, an hour past the turn's own last word
                                // at times: only a card entity takes so many
                                // changes.
                                let entity = live
                                    .as_ref()
                                    .and_then(|l| l.cards.first())
                                    .is_some_and(|card| card.card_id.is_some());
                                if let Some(background) = background.filter(|_| entity) {
                                    tail.extend(render::background_tail(&background));
                                }
                                (tail, words)
                            }
                        }
                    }
                    None => (Vec::new(), Vec::new()),
                };
                if topic.dialog_card.is_some() {
                    self.close_dialog(root).await;
                }
                // What the call under way is doing, and for how long, only
                // beside a working line: under a dialog the card holds still.
                let call = match step_is_logged {
                    // The terminal's own line for it, with its own time,
                    // for as long as the terminal draws it: after the call
                    // has ended too, until something follows it.
                    Some(step) => render::Underway {
                        doing: Some(step.title),
                        shown: true,
                        ..Default::default()
                    },
                    // A screen that shows steps, none of them the log's last
                    // call, says that call has ended.
                    None if working => render::Underway {
                        doing: transcript.call.doing.clone(),
                        elapsed: transcript
                            .call
                            .at
                            .and_then(|at| SystemTime::now().duration_since(at).ok()),
                        ended: another_step,
                        shown: false,
                    },
                    None => render::Underway::default(),
                };
                self.show_live(root, topic, (at, ordinal), &run, (tail, call), &words, live)
                    .await;
            }
            // Not working, and no turn ended to take over its cards: what it
            // showed is no longer in the log.
            None => {
                if let Some(gone) = live {
                    self.drop_live(root, &gone).await;
                }
            }
        }
        // The turn under way shows once its card is up; with nothing to
        // show yet, there is none.
        let shown_live = self
            .state
            .lock()
            .unwrap()
            .topics
            .get(root)
            .and_then(|t| t.live.as_ref())
            .filter(|live| !live.cards.is_empty())
            .map(|live| live.ordinal);
        self.settle_marks(root, standing.max(shown_live), in_turn)
            .await;
        if in_turn {
            return Ok(());
        }
        let waiting = !topic.outbox.is_empty();
        let dialog_shown = self.topic(root).is_some_and(|t| t.dialog_card.is_some());
        self.show_dialog(root, agent, waiting || dialog_shown).await
    }

    /// What Claude Code's screen shows of the turn under way that its log
    /// does not hold: the steps it draws as under way, top first, the lines
    /// over its input box while it works, and what it lists under the box as
    /// running in the background. Nothing when the screen can't be read.
    async fn working_lines(
        &self,
        session: &str,
        agent: &HerdrAgent,
    ) -> (
        Vec<ClaudeScreensStep>,
        Vec<String>,
        Option<ClaudeScreensBackground>,
    ) {
        // With its colours: they tell a step under way from a finished one,
        // and how a workflow stands.
        match self.herdr(session).screen(agent, true).await {
            Ok(screen) => (
                shown_steps(&screen),
                working_line(&screen),
                ClaudeScreens::background(&screen),
            ),
            Err(error) => {
                warn!("reading the screen of {}: {error:#}", agent.pane_id);
                (Vec::new(), Vec::new(), None)
            }
        }
    }

    /// Shows the turn under way in its one card: posts it the first time,
    /// then puts it in place of itself as it changes. A refused change
    /// leaves it as it was until the turn ends. `call` is what the call
    /// under way is doing, for the line of its run.
    #[allow(clippy::too_many_arguments)]
    async fn show_live(
        &self,
        root: &str,
        topic: &Topic,
        (at, ordinal): (usize, usize),
        run: &[Entry],
        (tail, call): (Vec<Value>, render::Underway),
        words: &[String],
        live: Option<Live>,
    ) {
        if run.is_empty() && tail.is_empty() {
            return;
        }
        let mut live = live.unwrap_or_else(|| Live {
            at,
            serial: topic.live_turns + 1,
            cards: Vec::new(),
            stuck: false,
            refusals: 0,
            ordinal,
            view: TurnView::Main,
            sequence: 0,
        });
        if live.stuck {
            return;
        }
        live.ordinal = ordinal;
        let progress = render::Progress::Running { call };
        let card = render::turn_card(root, ordinal, run, tail, live.view, &progress);
        let markdown = render::live_markdown(run, words);
        let what = format!("t{at}.{}", live.serial);
        let changed = self
            .lay_live(root, &what, &card, &markdown, &mut live, true)
            .await;
        // Feishu fails a change now and then ("Server Internal Error"): the
        // next look tries again, and only a card refused time after time
        // waits for the turn to end.
        match changed {
            Ok(()) => live.refusals = 0,
            Err(_) => {
                live.refusals += 1;
                live.stuck = live.refusals >= LIVE_REFUSALS;
            }
        }
        // A turn shown live before turns took one card each.
        for surplus in live.cards.split_off(live.cards.len().min(1)) {
            self.recall(&surplus.message_id).await;
        }
        self.update(|s| {
            if let Some(t) = s.topics.get_mut(root) {
                t.live_turns = t.live_turns.max(live.serial);
                t.live = Some(live);
            }
        });
    }

    /// The turn shown live has ended: its cards now hold it as the log has
    /// it. If they can't be changed, it is posted anew and they are taken
    /// back, so nothing of it is lost.
    async fn finish_live(&self, root: &str, live: &Live, run: &[Entry]) {
        let cards = [render::turn_card(
            root,
            live.ordinal,
            run,
            Vec::new(),
            live.view,
            &render::Progress::Ended,
        )];
        let markdown = render::turn_markdown(run);
        let mut ended = live.clone();
        let what = format!("t{}.{}", live.at, live.serial);
        let done = !live.stuck
            && self
                .lay_live(root, &what, &cards[0], &markdown, &mut ended, false)
                .await
                .is_ok();
        let mut shown = None;
        if done {
            for surplus in ended.cards.iter().skip(1) {
                self.recall(&surplus.message_id).await;
            }
            if let Some(card) = ended.cards.first() {
                // Out of streaming mode, the card's buttons answer at once
                // and its preview shows its words.
                if let Some(card_id) = &card.card_id {
                    ended.sequence += 1;
                    let config = json!({ "streaming_mode": false });
                    if let Err(error) = self
                        .feishu
                        .card_settings(card_id, &config, ended.sequence)
                        .await
                    {
                        warn!("ending a card's streaming in {root}: {error:#}");
                    }
                }
                shown = Some((card.message_id.clone(), card.card_id.clone()));
            }
        } else {
            self.drop_live(root, live).await;
            let id = uuid(root, &format!("t{}.{}f", live.at, live.serial), 0);
            match post_card(&self.feishu, root, &cards[0], &markdown, &id).await {
                Ok(sent) => shown = Some((sent.message_id, None)),
                Err(error) => warn!("posting to {root}: {error:#}"),
            }
        }
        if let Some((message_id, card_id)) = shown {
            let card = TurnCard {
                message_id,
                ordinal: live.ordinal,
                view: live.view,
                card_id,
                sequence: ended.sequence,
                at: Some(live.at),
                len: Some(run.len()),
                session: None,
            };
            self.remember_turn(root, card);
        }
        self.update(|s| {
            if let Some(t) = s.topics.get_mut(root)
                && t.live.as_ref().is_some_and(|l| l.serial == live.serial)
            {
                t.live = None;
            }
        });
    }

    /// Takes back the cards of a turn shown live that the log no longer has.
    async fn drop_live(&self, root: &str, live: &Live) {
        for card in &live.cards {
            self.recall(&card.message_id).await;
        }
        self.update(|s| {
            if let Some(t) = s.topics.get_mut(root)
                && t.live.as_ref().is_some_and(|l| l.serial == live.serial)
            {
                t.live = None;
            }
        });
    }

    async fn recall(&self, message_id: &str) {
        if let Err(error) = self.feishu.recall(message_id).await {
            warn!("taking back {message_id}: {error:#}");
        }
    }

    /// Keeps a turn's card for its buttons.
    fn remember_turn(&self, root: &str, card: TurnCard) {
        self.update(|s| {
            if let Some(t) = s.topics.get_mut(root) {
                t.turn_cards.retain(|c| c.message_id != card.message_id);
                t.turn_cards.push(card);
                let over = t.turn_cards.len().saturating_sub(TURN_CARDS_KEPT);
                t.turn_cards.drain(..over);
            }
        });
    }

    /// A turn card's button: the card that was tapped (`tapped`) shows its
    /// main view or a page of its whole output, in place. Cards are found by
    /// the message they are, since more than one can follow a message.
    async fn turn_view(
        &self,
        root: &str,
        ordinal: usize,
        view: TurnView,
        tapped: Option<&str>,
    ) -> Result<()> {
        let Some(topic) = self.topic(root) else {
            return Ok(());
        };
        let is_tapped = |message_id: &str, card_ordinal: usize| match tapped {
            Some(tapped) => message_id == tapped,
            None => card_ordinal == ordinal,
        };
        let live = topic
            .live
            .as_ref()
            .filter(|l| {
                l.cards
                    .first()
                    .is_some_and(|c| is_tapped(&c.message_id, l.ordinal))
            })
            .and_then(|l| Some((l.cards.first()?, l.sequence, l.at)));
        let (message_id, card_id, sequence, span, session) = match live {
            Some((card, sequence, at)) => (
                card.message_id.clone(),
                card.card_id.clone(),
                sequence,
                (Some(at), None),
                None,
            ),
            None => {
                let found = topic
                    .turn_cards
                    .iter()
                    .rev()
                    .find(|c| is_tapped(&c.message_id, c.ordinal));
                match found {
                    Some(card) => (
                        card.message_id.clone(),
                        card.card_id.clone(),
                        card.sequence,
                        (card.at, card.len),
                        card.session.clone(),
                    ),
                    None => return Ok(()),
                }
            }
        };
        let session_id = session.as_deref().unwrap_or(&topic.session_id);
        let run = self.run_of(session_id, ordinal, span)?;
        let progress = match live {
            Some(_) => render::Progress::Running {
                call: render::Underway::default(),
            },
            None => render::Progress::Ended,
        };
        let card = render::turn_card(root, ordinal, &run, Vec::new(), view, &progress);
        let sequence = sequence + 1;
        match &card_id {
            Some(card_id) => {
                let shown = render::streaming(&card, live.is_some());
                self.feishu.update_card(card_id, &shown, sequence).await?
            }
            None => self.feishu.patch(&message_id, &card).await?,
        }
        self.update(|s| {
            let Some(t) = s.topics.get_mut(root) else {
                return;
            };
            let shown = |l: &Live| l.cards.first().is_some_and(|c| c.message_id == message_id);
            match t.live.as_mut().filter(|l| shown(l)) {
                Some(live) => {
                    live.view = view;
                    live.sequence = live.sequence.max(sequence);
                    // The next look puts the working line back.
                    if let Some(card) = live.cards.first_mut() {
                        card.hash = 0;
                    }
                }
                None => {
                    let found = t
                        .turn_cards
                        .iter_mut()
                        .rev()
                        .find(|c| c.message_id == message_id);
                    if let Some(card) = found {
                        card.view = view;
                        card.sequence = card.sequence.max(sequence);
                    }
                }
            }
        });
        Ok(())
    }

    /// What a card after the topic's `ordinal`th message shows, as the log
    /// has it: its own entries (`at`, and `len` of them, while they still
    /// follow that message), or else all that follows the message.
    fn run_of(
        &self,
        session_id: &str,
        ordinal: usize,
        (at, len): (Option<usize>, Option<usize>),
    ) -> Result<Vec<Entry>> {
        let log = self
            .claude
            .log(session_id)
            .ok_or_else(|| anyhow!("the log of {session_id} is gone"))?;
        let mut scanner = Scanner::default();
        scanner.feed(&std::fs::read(log)?);
        let entries = scanner.snapshot().map(|t| t.entries).unwrap_or_default();
        let start = match ordinal {
            0 => 0,
            n => entries
                .iter()
                .enumerate()
                .filter(|(_, e)| e.kind == EntryKind::User)
                .nth(n - 1)
                .map_or(entries.len(), |(i, _)| i + 1),
        };
        let end = entries[start..]
            .iter()
            .position(|e| e.kind == EntryKind::User)
            .map_or(entries.len(), |n| start + n);
        // Its own entries, if the log still reads as it did: a reader that
        // reads it otherwise falls back to the whole span.
        let (start, end) = match at {
            Some(at) if (start..end).contains(&at) => {
                let own_end = len.map_or(end, |len| (at + len).min(end));
                (at, own_end)
            }
            _ => (start, end),
        };
        Ok(entries[start..end].to_vec())
    }

    /// Puts a turn's one card where its live state shows it. The first time,
    /// a card entity (CardKit) is made and sent, streaming while the turn
    /// runs: an edited message stops taking changes after a few dozen, an
    /// entity takes as many as a turn needs. Without leave to make one, the
    /// card goes out as a message and is edited as before.
    async fn lay_live(
        &self,
        root: &str,
        what: &str,
        card: &Value,
        markdown: &str,
        live: &mut Live,
        streaming: bool,
    ) -> Result<()> {
        let shown_card = render::streaming(card, streaming);
        let hash = fnv(shown_card.to_string().as_bytes());
        match live.cards.first_mut() {
            Some(shown) if shown.hash == hash => Ok(()),
            Some(shown) => {
                let changed = match &shown.card_id {
                    Some(card_id) => {
                        live.sequence += 1;
                        self.feishu
                            .update_card(card_id, &shown_card, live.sequence)
                            .await
                    }
                    None => self.feishu.patch(&shown.message_id, card).await,
                };
                if let Err(error) = changed {
                    warn!("changing a card in {root}: {error:#}");
                    return Err(error);
                }
                shown.hash = hash;
                Ok(())
            }
            None => match self.feishu.create_card(&shown_card).await {
                Ok(card_id) => {
                    let content = json!({ "type": "card", "data": { "card_id": card_id } });
                    let sent = self
                        .feishu
                        .reply(root, "interactive", &content, &uuid(root, what, 0))
                        .await?;
                    live.cards.push(LiveCard {
                        message_id: sent.message_id,
                        hash,
                        card_id: Some(card_id),
                    });
                    Ok(())
                }
                Err(error) => {
                    debug!("no card entity in {root} ({error:#}); sending the card as a message");
                    let cards = std::slice::from_ref(card);
                    self.lay_cards(root, what, cards, markdown, &mut live.cards)
                        .await
                }
            },
        }
    }

    /// Puts `cards` where `laid` shows a turn: changes the cards that differ,
    /// posts the ones it lacks. Stops at the first refusal.
    async fn lay_cards(
        &self,
        root: &str,
        what: &str,
        cards: &[Value],
        markdown: &str,
        laid: &mut Vec<LiveCard>,
    ) -> Result<()> {
        for (part, card) in cards.iter().enumerate() {
            let hash = fnv(card.to_string().as_bytes());
            match laid.get_mut(part) {
                Some(shown) if shown.hash == hash => {}
                Some(shown) => {
                    if let Err(error) = self.feishu.patch(&shown.message_id, card).await {
                        warn!("changing a card in {root}: {error:#}");
                        return Err(error);
                    }
                    shown.hash = hash;
                }
                None => {
                    let id = uuid(root, what, part);
                    let sent = self.feishu.reply(root, "interactive", card, &id).await;
                    match sent {
                        Ok(sent) => laid.push(LiveCard {
                            message_id: sent.message_id,
                            hash,
                            card_id: None,
                        }),
                        Err(error) => {
                            // Refused as a card: the words go out as a post,
                            // which can't change, so the turn posts anew at its end.
                            warn!("card refused in {root} ({error:#}); posting it");
                            if let Err(error) =
                                post_markdown(&self.feishu, root, markdown, &format!("{id}p")).await
                            {
                                warn!("posting to {root}: {error:#}");
                            }
                            return Err(error);
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Claude Code quit before it wrote its log, as when told not to trust
    /// a new folder. After a few looks, what it was handed is marked as not
    /// arrived, and the shell it leaves in the bridge's tab closes.
    async fn quit_early(&self, root: &str, topic: &Topic) -> Result<()> {
        let gone = self.update(|s| {
            s.topics
                .get_mut(root)
                .map(|t| t.outbox.unread_by_a_quit_agent(QUIT_LOOKS))
                .unwrap_or_default()
        });
        if gone.is_empty() {
            return Ok(());
        }
        for message in &gone {
            self.unmark(&message.message_id, message.reaction_id.as_deref())
                .await;
            self.react(&message.message_id, mark::FAILED).await;
        }
        if let Some(pane) = &topic.pane {
            let herdr = self.herdr(&self.session);
            let holds_an_agent = herdr.agents().await?.iter().any(|a| a.pane_id == *pane);
            if !holds_an_agent {
                let _ = herdr.close_pane(pane).await;
            }
            self.update(|s| {
                if let Some(t) = s.topics.get_mut(root) {
                    t.pane = None;
                }
            });
        }
        self.say(root, "Not sent: Claude Code quit before reading it.")
            .await
    }

    async fn post_piece(&self, root: &str, piece: &Piece) {
        let result = match piece {
            Piece::Typed { at, text } => post_markdown(
                &self.feishu,
                root,
                &render::desk_message(text),
                &self.placed_id(root, &format!("u{at}")),
            )
            .await
            .map(drop),
            Piece::Turn { at, run, ordinal } => {
                let card = render::turn_card(
                    root,
                    *ordinal,
                    run,
                    Vec::new(),
                    TurnView::Main,
                    &render::Progress::Ended,
                );
                let markdown = render::turn_markdown(run);
                let id = self.placed_id(root, &format!("t{at}"));
                post_card(&self.feishu, root, &card, &markdown, &id)
                    .await
                    .map(|sent| {
                        let card = TurnCard {
                            message_id: sent.message_id,
                            ordinal: *ordinal,
                            view: TurnView::Main,
                            card_id: None,
                            sequence: 0,
                            at: Some(*at),
                            len: Some(run.len()),
                            session: None,
                        };
                        self.remember_turn(root, card)
                    })
            }
        };
        if let Err(error) = result {
            warn!("posting to {root}: {error:#}");
        }
    }

    /// The agent's dialog, with a button per choice, once per dialog; once
    /// it leaves the screen its card keeps the words and loses the buttons.
    /// The screen is read when Herdr says the agent is blocked, and also
    /// when `look`: while a message waits to land, the log has not begun or
    /// a dialog's card is up, when a dialog Herdr misses would hold it up.
    async fn show_dialog(
        &self,
        root: &str,
        agent: Option<&(String, HerdrAgent)>,
        look: bool,
    ) -> Result<()> {
        let dialog = match agent {
            Some((session, agent)) if look || agent.status == HerdrAgentStatus::Blocked => {
                self.dialog_on_screen(session, agent).await?
            }
            // Unread, and Herdr does not see every dialog: as it was.
            Some((_, agent)) if agent.status != HerdrAgentStatus::Working => return Ok(()),
            _ => None,
        };
        let Some(dialog) = dialog else {
            self.close_dialog(root).await;
            return Ok(());
        };
        let fingerprint = dialog_fingerprint(&dialog);
        if self
            .topic(root)
            .is_some_and(|t| t.dialog.as_deref() == Some(&fingerprint))
        {
            return Ok(());
        }
        self.close_dialog(root).await;
        self.update(|s| {
            if let Some(t) = s.topics.get_mut(root) {
                t.dialog = Some(fingerprint.clone());
            }
        });
        let card = dialog_card(root, &dialog, &fingerprint);
        // The same dialog may come again later: its card is a new message.
        let at = self.topic(root).map_or(0, |t| t.shown_at);
        let sent = post_card(
            &self.feishu,
            root,
            &card,
            &render::fenced(&dialog),
            &self.placed_id(root, &format!("d{}.{at}", &fingerprint[..8])),
        )
        .await?;
        self.update(|s| {
            if let Some(t) = s.topics.get_mut(root) {
                t.dialog_card = Some(DialogCard {
                    message_id: sent.message_id,
                    text: dialog,
                });
            }
        });
        Ok(())
    }

    /// The dialog left the screen: its card keeps the words, without buttons.
    async fn close_dialog(&self, root: &str) {
        let card = self.update(|s| {
            let t = s.topics.get_mut(root)?;
            t.dialog = None;
            t.dialog_card.take()
        });
        if let Some(card) = card
            && let Err(error) = self
                .feishu
                .patch(&card.message_id, &closed_dialog_card(&card.text))
                .await
        {
            warn!("taking the buttons off a dialog in {root}: {error:#}");
        }
    }

    /// Claude Code's `/btw` panel as a card of its own: posted when the
    /// panel comes up, changed in place as its answer comes, and left with
    /// its words and without buttons once the panel closes. A side question
    /// sent from the topic has landed once its panel shows: the log never
    /// will have it.
    async fn show_side(&self, root: &str, side: Option<&ClaudeScreensSideQuestion>) {
        let shown = self.topic(root).and_then(|t| t.side_card);
        match (side, shown) {
            (None, None) => {}
            (None, Some(_)) => self.close_side(root).await,
            (Some(side), Some(card)) if card.question == side.question => {
                if card.text == side.text {
                    return;
                }
                let fresh = side_card(root, side);
                match self.feishu.patch(&card.message_id, &fresh).await {
                    Ok(()) => self.update(|s| {
                        if let Some(c) = s.topics.get_mut(root).and_then(|t| t.side_card.as_mut()) {
                            c.text = side.text.clone();
                        }
                    }),
                    Err(error) => warn!("changing the side question in {root}: {error:#}"),
                }
            }
            (Some(side), shown) => {
                if shown.is_some() {
                    self.close_side(root).await;
                }
                let landed = self.update(|s| {
                    let Some(t) = s.topics.get_mut(root) else {
                        return Vec::new();
                    };
                    let ids: Vec<String> = t
                        .outbox
                        .messages
                        .iter()
                        .filter(|m| ClaudeScreens::is_side_question(&m.text))
                        .map(|m| m.message_id.clone())
                        .collect();
                    ids.iter().filter_map(|id| t.outbox.remove(id)).collect()
                });
                let fingerprint = dialog_fingerprint(&side.question);
                let at = self.topic(root).map_or(0, |t| t.shown_at);
                let sent = post_card(
                    &self.feishu,
                    root,
                    &side_card(root, side),
                    &render::fenced(&side.text),
                    &self.placed_id(root, &format!("b{}.{at}", &fingerprint[..8])),
                )
                .await;
                match sent {
                    Ok(sent) => self.update(|s| {
                        if let Some(t) = s.topics.get_mut(root) {
                            t.side_card = Some(SideCard {
                                message_id: sent.message_id,
                                question: side.question.clone(),
                                text: side.text.clone(),
                            });
                        }
                    }),
                    Err(error) => warn!("posting the side question in {root}: {error:#}"),
                }
                // The panel's card answers the question that opened it.
                for message in landed {
                    self.unmark(&message.message_id, message.reaction_id.as_deref())
                        .await;
                }
            }
        }
    }

    /// The panel closed: its card keeps the words, without buttons.
    async fn close_side(&self, root: &str) {
        let card = self.update(|s| s.topics.get_mut(root)?.side_card.take());
        if let Some(card) = card
            && let Err(error) = self
                .feishu
                .patch(&card.message_id, &closed_dialog_card(&card.text))
                .await
        {
            warn!("taking the buttons off a side question in {root}: {error:#}");
        }
    }

    /// Closes a tab the bridge opened, or one a group took over, once its
    /// session has sat idle past the prompt cache: at its prompt with an
    /// empty box, nothing running in the background and no scheduled task to
    /// come, not in front, its log unchanged for the hour (six for a
    /// conversation big enough for idle compaction). As `AgentIdleTabs`.
    async fn close_if_idle(
        &self,
        root: &str,
        topic: &Topic,
        agent: Option<&(String, HerdrAgent)>,
        log: &Path,
    ) -> Result<()> {
        let Some((session, agent)) = agent else {
            return Ok(());
        };
        // The bridge's own Herdr session holds only its tabs and the ones a
        // topic took over; a tab anywhere else (the desk, an app) is never
        // closed. Herdr's name for a tab can't tell: it drops it at times.
        if *session != self.session
            || !agent.status.accepts_prompt()
            || agent.focused
            || !topic.outbox.is_empty()
        {
            return Ok(());
        }
        let modified = std::fs::metadata(log)?.modified()?;
        let idle = SystemTime::now()
            .duration_since(modified)
            .unwrap_or_default();
        if idle < IDLE_AFTER {
            return Ok(());
        }
        if idle < BIG_IDLE_AFTER
            && claude_home::context_tokens(log).unwrap_or(0) >= COMPACTABLE_TOKENS
        {
            return Ok(());
        }
        let herdr = self.herdr(session);
        let screen = herdr.screen(agent, true).await?;
        // The log stands still while a workflow, an agent or a shell command
        // runs in the background, and closing the tab would end it.
        let plain_read = !agent.screen_has_colours();
        if !AgentIdleTabs::rests_empty(&screen, AgentKind::Claude, plain_read) {
            return Ok(());
        }
        if claude_home::runs_later(log)? {
            return Ok(());
        }
        // The bridge tidying its own tabs: nothing in the conversation changed.
        info!("closing idle tab of topic {root}");
        herdr.close_pane(&agent.pane_id).await
    }
}

/// What the topic still has to show from the log, from entry `shown` on:
/// messages typed elsewhere, and the agent's runs. A run still being
/// written waits until the agent stops working.
#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
    Typed {
        at: usize,
        text: String,
    },
    Turn {
        at: usize,
        run: Vec<crate::transcript::Entry>,
        /// The person's messages before it in the log, which finds it.
        ordinal: usize,
    },
}

/// A card the bridge sent, found by its message id.
enum OwnCard {
    /// A turn's card: the session whose log it shows, the turn's ordinal,
    /// and where its own entries are.
    Turn(String, usize, (Option<usize>, Option<usize>)),
    /// A dialog's card, with the dialog's words.
    Dialog(String),
    /// The card holding a resumed session's earlier conversation.
    History,
}

/// The owner's words with what they quoted, each quote a Markdown quote
/// block above them, as one pastes a passage to ask about it.
pub fn with_quotes(quotes: &[&str], words: &str) -> String {
    let block = quotes
        .iter()
        .map(|quote| {
            quote
                .lines()
                .map(|line| match line.trim_end() {
                    "" => ">".to_string(),
                    line => format!("> {line}"),
                })
                .collect::<Vec<_>>()
                .join("\n")
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    if block.is_empty() {
        words.to_string()
    } else if words.is_empty() {
        block
    } else {
        format!("{block}\n\n{words}")
    }
}

pub fn pieces(
    transcript: &Transcript,
    shown: usize,
    from_topic: &std::collections::BTreeSet<usize>,
    settled: bool,
) -> (Vec<Piece>, usize) {
    let entries = &transcript.entries;
    let mut ordinal = entries[..shown.min(entries.len())]
        .iter()
        .filter(|e| e.kind == EntryKind::User)
        .count();
    let mut pieces = Vec::new();
    let mut at = shown;
    while at < entries.len() {
        if entries[at].kind == EntryKind::User {
            if !from_topic.contains(&ordinal) {
                pieces.push(Piece::Typed {
                    at,
                    text: entries[at].text.clone(),
                });
            }
            ordinal += 1;
            at += 1;
            continue;
        }
        let end = entries[at..]
            .iter()
            .position(|e| e.kind == EntryKind::User)
            .map_or(entries.len(), |n| at + n);
        if end == entries.len() && !settled {
            break;
        }
        pieces.push(Piece::Turn {
            at,
            run: entries[at..end].to_vec(),
            ordinal,
        });
        at = end;
    }
    (pieces, at)
}

/// Of what a topic has yet to post, what it posts on the bridge's first look
/// after a start: the latest exchange (the person's last message and the
/// turn after it), unless the session has been `still` for
/// [`QUIET_AFTER`], and the turn whose live card was up when the bridge
/// stopped, which ends in place. The turns between stay in the session,
/// where Claude Code keeps them; the topic shows where it stands.
fn latest_only(
    posts: Vec<Piece>,
    entries: &[crate::transcript::Entry],
    live_at: Option<usize>,
    still: bool,
) -> Vec<Piece> {
    let last = match entries.iter().rposition(|e| e.kind == EntryKind::User) {
        _ if still => usize::MAX,
        Some(last) => last,
        None => 0,
    };
    posts
        .into_iter()
        .filter(|piece| match piece {
            Piece::Typed { at, .. } => *at >= last,
            Piece::Turn { at, .. } => *at >= last || Some(*at) == live_at,
        })
        .collect()
}

/// Where a resumed session's earlier conversation ends: all of it, or, while
/// it works, up to the turn under way (which starts after the last message).
fn history_end(entries: &[crate::transcript::Entry], working: bool) -> usize {
    if !working {
        return entries.len();
    }
    entries
        .iter()
        .rposition(|e| e.kind == EntryKind::User)
        .map_or(0, |n| n + 1)
}

/// "5m ago", "3h ago", "2d ago".
fn ago(age: Duration) -> String {
    let minutes = age.as_secs() / 60;
    match minutes {
        0..60 => format!("{minutes}m ago"),
        60..1440 => format!("{}h ago", minutes / 60),
        _ => format!("{}d ago", minutes / 1440),
    }
}

/// The Claude Code running in `pane`, if Herdr sees one there.
async fn claude_in<H: AgentHost + Clone + 'static>(
    herdr: &Herdr<H>,
    pane: &str,
) -> Option<HerdrAgent> {
    herdr
        .agents()
        .await
        .ok()?
        .into_iter()
        .find(|agent| agent.pane_id == pane && agent.is_claude())
}

/// The steps under way a screen read with its colours shows, as many as a
/// card has room for: the [`MOST_STEPS`] nearest the working line, each
/// with its first [`STEP_LINES`] lines.
fn shown_steps(screen: &str) -> Vec<ClaudeScreensStep> {
    let mut steps = ClaudeScreens::steps(screen);
    steps.drain(..steps.len().saturating_sub(MOST_STEPS));
    for step in &mut steps {
        step.under.truncate(STEP_LINES);
    }
    steps
}

/// The lines Claude Code draws over its input box while it works, read
/// off a screen with its colours: the working line, then those under it
/// down to the box. Empty when the screen shows none.
fn working_line(screen: &str) -> Vec<String> {
    ClaudeScreens::activity(&ClaudeInputBox::plain_text(screen))
        .map(|activity| {
            std::iter::once(activity.line(0))
                .chain(activity.notes)
                .collect()
        })
        .unwrap_or_default()
}

fn as_strs(words: &[String]) -> Vec<&str> {
    words.iter().map(String::as_str).collect()
}

/// FNV-1a: the same for the same bytes on every build, as stored hashes need.
fn fnv(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// What a topic counted by an older reader shows, counted by this one: the
/// log read again up to where the topic had read it, all of it if the
/// topic had shown all it read, else up to the turn that was under way
/// (which starts after the person's last message). Whatever came later
/// posts as usual, so nothing is lost; at worst a part of a turn shown
/// before a dialog shows again. A topic counted before topics kept their
/// place keeps its count.
fn recount(log: &Path, topic: &Topic) -> Result<usize> {
    use std::io::Read;
    if topic.shown == 0 || topic.shown_at == 0 {
        return Ok(topic.shown);
    }
    let mut file = std::fs::File::open(log)?.take(topic.shown_at);
    let mut scanner = Scanner::default();
    let mut chunk = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        scanner.feed(&chunk[..n]);
    }
    let entries = scanner.snapshot().map(|t| t.entries).unwrap_or_default();
    if topic.caught_up {
        return Ok(entries.len());
    }
    let last_message = entries.iter().rposition(|e| e.kind == EntryKind::User);
    Ok(last_message.map_or(0, |n| n + 1))
}

/// Reads what the log gained since the last look; true when it grew.
fn read_more(tail: &mut Tail) -> Result<bool> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(&tail.path)?;
    let size = file.metadata()?.len();
    if size < tail.offset {
        // Rewritten from the start: read it again.
        tail.offset = 0;
        tail.scanner = Scanner::default();
    }
    if size == tail.offset {
        return Ok(false);
    }
    file.seek(SeekFrom::Start(tail.offset))?;
    let mut chunk = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        tail.scanner.feed(&chunk[..n]);
        tail.offset += n as u64;
    }
    Ok(true)
}

/// `agents` (each with its Herdr session) as they are now: Herdr's list,
/// with the moves found earlier and those the logs show now (see
/// `Bridge::agents`).
fn followed<H: AgentHost + Clone + 'static>(
    host: H,
    home: &AgentHome,
    listed: Vec<(String, HerdrAgent)>,
    force: bool,
) -> Vec<(String, HerdrAgent)> {
    let connection = host.id();
    let memory = PaneSessionMemory::shared();
    let herdr: Vec<HerdrAgent> = listed.iter().map(|(_, a)| a.clone()).collect();
    memory.forget(&connection, &herdr);
    let looked: Vec<HerdrAgent> = herdr
        .iter()
        .map(|agent| match memory.look(&connection, agent) {
            PaneSessionMemoryLook::Herdr => agent.clone(),
            PaneSessionMemoryLook::Session { id } => agent.running(&id),
            PaneSessionMemoryLook::Unknown => agent.without_session(),
        })
        .collect();
    let now = AgentRemote::new(Arc::new(host)).follow_clears(
        home,
        &looked,
        force,
        muxview_core::time::now_millis(),
    );
    listed
        .into_iter()
        .zip(now)
        .map(|((session, named), mut agent)| {
            if named.session_id.is_some() && agent.session_id.is_none() {
                agent.name = None;
            }
            (session, agent)
        })
        .collect()
}

/// Whether a message moves Claude Code on to another session: `/new` and
/// its aliases, or `/resume` (`/continue`).
fn moves_on(text: &str) -> bool {
    let first = text.split_whitespace().next().unwrap_or("");
    ClaudeNewSession::starts(text) || first == "/resume" || first == "/continue"
}

/// Whether `agent` runs the Claude Code session `session_id`: Herdr says so,
/// or, while Herdr knows no session for it, it is the tab the bridge
/// started for that session.
fn runs(agent: &HerdrAgent, session_id: &str) -> bool {
    if !agent.is_claude() {
        return false;
    }
    match agent.session_id.as_deref() {
        Some(id) => id.eq_ignore_ascii_case(session_id),
        None => agent.name.as_deref() == Some(HerdrCLI::agent_name(session_id).as_str()),
    }
}

/// A short, stable fingerprint of a dialog's text (FNV-1a).
pub fn dialog_fingerprint(dialog: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in dialog.trim().bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

fn dialog_card(root: &str, dialog: &str, fingerprint: &str) -> Value {
    content::card(dialog_elements(root, dialog, fingerprint))
}

/// A dialog's words and a button per choice, plus Esc.
fn dialog_elements(root: &str, dialog: &str, fingerprint: &str) -> Vec<Value> {
    let keys = AgentScreenText::choice_keys(dialog);
    let mut presses: Vec<(String, String)> = keys.iter().map(|k| (k.clone(), k.clone())).collect();
    if presses.is_empty() {
        presses = unnumbered_choices(dialog)
            .into_iter()
            .map(|(label, keys)| (button_label(&label), keys.join(" ")))
            .collect();
    }
    if presses.is_empty() {
        presses = vec![
            ("↑".into(), "up".into()),
            ("↓".into(), "down".into()),
            ("Enter".into(), "enter".into()),
        ];
    }
    presses.push(("Esc".into(), "esc".into()));
    let mut elements = vec![content::markdown(&render::fenced(dialog))];
    elements.extend(presses.into_iter().map(|(label, keys)| {
        content::callback_button(
            &label,
            json!({ "topic": root, "keys": keys, "dialog": fingerprint }),
        )
    }));
    elements
}

/// A dialog's card once it is answered or gone: its words, no buttons.
fn closed_dialog_card(dialog: &str) -> Value {
    content::card(vec![content::markdown(&render::fenced(dialog))])
}

/// Claude Code's `/btw` panel: its words and a button per key its footer
/// offers. Its `c` copies on the computer Claude Code runs on; the card's
/// words can be copied in Feishu, so it has no button.
fn side_card(root: &str, side: &ClaudeScreensSideQuestion) -> Value {
    let fingerprint = dialog_fingerprint(&side.question);
    let mut elements = vec![content::markdown(&render::fenced(&side.text))];
    elements.extend(
        side.keys
            .iter()
            .filter(|k| k.key != ClaudeScreensSideQuestion::COPY_KEY)
            .map(|k| {
                let label = if k.key == "esc" {
                    "Esc"
                } else {
                    k.label.as_str()
                };
                content::callback_button(
                    label,
                    json!({ "topic": root, "keys": k.key, "side": fingerprint }),
                )
            }),
    );
    content::card(elements)
}

/// Whether a dialog has a choice under the cursor (`❯`).
fn has_a_cursor(dialog: &str) -> bool {
    dialog
        .lines()
        .any(|line| line.trim_start().starts_with('❯'))
}

/// A list of choices without numbers, as Claude Code asks some things
/// (`❯ No, exit` over `  Yes, I trust this folder`): each choice, and the
/// keys that move the cursor to it and pick it. The choices are the lines
/// whose text starts in the cursor line's text column, next to it with no
/// blank line between.
fn unnumbered_choices(dialog: &str) -> Vec<(String, Vec<&'static str>)> {
    let lines: Vec<Vec<char>> = dialog.lines().map(|l| l.chars().collect()).collect();
    let Some(at) = lines.iter().position(|line| {
        let text: String = line.iter().collect();
        let rest = text.trim_start();
        rest.starts_with('❯')
            && !rest[3..]
                .trim_start()
                .starts_with(|c: char| c.is_ascii_digit())
    }) else {
        return Vec::new();
    };
    let cursor = &lines[at];
    let mark = cursor.iter().position(|&c| c == '❯').unwrap_or(0);
    let Some(column) = (mark + 1..cursor.len()).find(|&i| !cursor[i].is_whitespace()) else {
        return Vec::new();
    };
    let is_choice = |line: &Vec<char>| {
        line.len() > column
            && line[..column].iter().all(|c| c.is_whitespace())
            && !line[column].is_whitespace()
    };
    let first = (0..at)
        .rev()
        .take_while(|&i| is_choice(&lines[i]))
        .last()
        .unwrap_or(at);
    let last = (at + 1..lines.len())
        .take_while(|&i| is_choice(&lines[i]))
        .last()
        .unwrap_or(at);
    (first..=last)
        .map(|i| {
            let label: String = lines[i][column..].iter().collect();
            let mut keys = if i < at {
                vec!["up"; at - i]
            } else {
                vec!["down"; i - at]
            };
            keys.push("enter");
            (label.trim().to_string(), keys)
        })
        .collect()
}

/// A button's text: the choice, shortened if long; the card above shows it
/// whole.
fn button_label(choice: &str) -> String {
    const LONGEST: usize = 40;
    if choice.chars().count() <= LONGEST {
        return choice.to_string();
    }
    let short: String = choice.chars().take(LONGEST - 1).collect();
    format!("{short}…")
}

fn toast(kind: &str, text: &str) -> Value {
    json!({ "toast": { "type": kind, "content": text } })
}

/// Runs the bridge for good: Feishu's pushes, and a look over the logs and
/// tabs every couple of seconds.
pub async fn run(config: crate::config::Config, state_dir: &Path) -> Result<()> {
    use crate::lark::api::Api;
    use crate::lark::ws;

    if config.owner_open_id.is_empty() {
        bail!("owner_open_id is not set; run `feishu-bridge setup`");
    }
    let api = Arc::new(Api::new(&config)?);
    let bot = loop {
        match api.bot_open_id().await {
            Ok(id) => break id,
            Err(error) => {
                warn!("bot info: {error:#}; trying again in 30s");
                tokio::time::sleep(Duration::from_secs(30)).await;
            }
        }
    };
    let systemd = std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path).any(|dir| dir.join("systemd-run").is_file())
    });
    let settings = Settings {
        session: config.herdr_session.clone(),
        owner: config.owner_open_id.clone(),
        bot,
        app_id: config.app_id.clone(),
        claude: ClaudeHome::from_env(),
        store: Store::new(state_dir),
        systemd,
        default_dir: config.default_dir.clone(),
        start: config.start(),
    };
    let host = LoginEnvHost::new(Arc::new(LocalHost));
    let bridge = Bridge::new(api.clone(), host, settings)?;
    info!("bridge running for Herdr session {}", config.herdr_session);
    tokio::spawn(ws::run(api, Arc::new(Pushes(bridge.clone()))));
    loop {
        if let Err(error) = bridge.sweep().await {
            warn!("sweep: {error:#}");
        }
        tokio::time::sleep(SWEEP_EVERY).await;
    }
}
