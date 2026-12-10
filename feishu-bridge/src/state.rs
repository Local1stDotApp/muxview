//! What the bridge remembers between runs:
//! `~/.local/state/xfiles-feishu-bridge/state.json`.
//!
//! - Groups: the folder each group's sessions run in.
//! - Topics: which Claude Code session each topic belongs to, and how much
//!   of its log the topic already shows. Every @-mention of the bot opens
//!   one, whatever it asked; the session starts with the first message
//!   meant for Claude Code.
//! - The ids of messages already handled, so a push Feishu repeats is not
//!   typed into the agent twice.
//!
//! It is the bridge's own file, written whole and renamed into place, so a
//! crash never leaves half of it.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::bridge::outbox::Outbox;

/// Message ids remembered against repeated pushes.
const HANDLED: usize = 4096;

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct State {
    /// By chat id.
    #[serde(default)]
    pub groups: BTreeMap<String, Group>,
    /// By the topic's root message id: the message that @-mentioned the bot,
    /// which every reply in the topic names as its root.
    #[serde(default)]
    pub topics: BTreeMap<String, Topic>,
    /// The roots of topics whose session went on in another topic
    /// (`//resume` there). They are left alone from then on: nothing said
    /// or tapped in one is answered, and an @-mention there opens nothing.
    #[serde(default)]
    pub released: BTreeSet<String>,
    #[serde(default)]
    handled: VecDeque<String>,
}

/// The "on it" mark under one of the owner's messages that the bridge has
/// yet to answer. It tells the owner the message was heard, and goes once
/// an answer stands in the topic, which says as much.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
    pub message_id: String,
    pub reaction_id: String,
    /// The ordinal its turn's card carries: the person's messages before
    /// that turn in the log. None for a command, which the next card that
    /// stands answers.
    pub turn: Option<usize>,
    /// Looks in a row that found no answer and the agent in no turn. After
    /// a few, nothing more is coming, and the mark goes.
    #[serde(default)]
    pub idle_looks: u32,
}

/// A message for Claude Code that came before the topic had a folder.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Waiting {
    pub message_id: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Group {
    /// The folder new sessions in this group start in.
    pub cwd: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Topic {
    pub chat_id: String,
    pub thread_id: Option<String>,
    /// The Claude Code session the topic shows. One topic, one session log.
    /// Chosen when the topic opens; the session starts with the first
    /// message meant for it.
    pub session_id: String,
    /// The folder the session runs in. Unset until the group has one.
    pub cwd: Option<String>,
    /// The message that will start the session once the folder is picked.
    #[serde(default)]
    pub waiting: Option<Waiting>,
    /// The pane the bridge last started the session in.
    #[serde(default)]
    pub pane: Option<String>,
    /// A desk tab the group took over: it closes when idle like the
    /// bridge's own.
    #[serde(default)]
    pub adopted: bool,
    /// How many of the transcript's entries the topic already shows.
    #[serde(default)]
    pub shown: usize,
    /// The reader that counted `shown` ([`crate::transcript::READER`]); 0
    /// before topics recorded it.
    #[serde(default)]
    pub reader: u64,
    /// How far into the log the topic had read when it counted `shown`,
    /// and whether everything read so far was shown (else the turn under
    /// way was still to come). A new reader counts again from there.
    #[serde(default)]
    pub shown_at: u64,
    #[serde(default)]
    pub caught_up: bool,
    /// Messages typed in the topic that the log does not show yet.
    #[serde(default)]
    pub outbox: Outbox,
    /// Which of the person's messages in the log (counted among theirs)
    /// came from the topic, so they are not posted again.
    #[serde(default)]
    pub from_topic: BTreeSet<usize>,
    /// The dialog the topic last showed buttons for, by fingerprint.
    #[serde(default)]
    pub dialog: Option<String>,
    /// The card that shows that dialog, to take its buttons off once the
    /// dialog leaves the screen.
    #[serde(default)]
    pub dialog_card: Option<DialogCard>,
    /// The card showing Claude Code's side-question panel (`/btw`) while it
    /// is up: it changes with the panel, and keeps its words once Esc
    /// closes it.
    #[serde(default)]
    pub side_card: Option<SideCard>,
    /// The turn under way, shown live in cards that change in place.
    #[serde(default)]
    pub live: Option<Live>,
    /// How many turns the topic has shown live, which keeps each one's
    /// messages apart.
    #[serde(default)]
    pub live_turns: u64,
    /// How many times a `/clear` carried the topic on into a new log, whose
    /// places start again: the ids of posts made at a place say it, as
    /// Feishu takes a repeated id for the post it already made.
    #[serde(default)]
    pub moves: u64,
    /// The card holding the conversation the session had before `//resume`
    /// brought it into the topic.
    #[serde(default)]
    pub history: Option<HistoryCard>,
    /// The cards of the turns that ended, the newest last, for their
    /// buttons: each turn is one card.
    #[serde(default)]
    pub turn_cards: Vec<TurnCard>,
    /// What the owner quoted with no words of their own: it goes to Claude
    /// Code with their next message here.
    #[serde(default)]
    pub held_quote: Option<String>,
    /// A topic someone else opened, which an @-mention made a session's:
    /// only the owner's @-mentions there go to Claude Code.
    #[serde(default)]
    pub shared: bool,
    /// The marks under messages that landed and are not answered yet.
    #[serde(default)]
    pub marks: Vec<Mark>,
    /// In such a topic, when (ms) the last message the session heard was
    /// sent; each @-mention brings what was said after it.
    #[serde(default)]
    pub thread_upto: Option<u64>,
}

/// What a turn's card shows: the turn as Claude Code's main view shows it
/// (a page of it, when even that is too long for a card), with at most one
/// of its folds open in place.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TurnView {
    #[default]
    Main,
    MainPage(usize),
    /// A page of the whole turn's output, which cards showed before a tap
    /// opened one fold. Cards posted then still ask for it, and saved state
    /// may hold it; it reads as `Main`.
    Output(usize),
    /// One fold open under its line: the run of tools, the lone call or the
    /// compaction that starts at entry `at` of the turn, at `page` of what
    /// it holds. The rest of the card is as `back` has it: the main view,
    /// or that page of it. Folding it again shows exactly that.
    ///
    /// `alone` says the card had no room for the fold when its line was
    /// tapped, so it opened in the card's place. A fold opened in place
    /// stays there only while it fits: when a turn still running fills the
    /// card, the fold folds itself, and the turn stays in view.
    Open {
        at: usize,
        page: usize,
        back: Option<usize>,
        #[serde(default)]
        alone: bool,
    },
}

/// Where a history card stands in an exchange: on one of the exchange's
/// own pages (its words, each run of tools folded to a line), or with one
/// of its folds open in place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum HistoryPage {
    Words(usize),
    /// A page of the exchange's whole output, which cards showed before a
    /// tap opened one fold. Cards posted then still ask for it, and saved
    /// state may hold it; it reads as the exchange's first page.
    Output {
        output: usize,
    },
    /// The fold that starts at entry `open` of the exchange's run, open
    /// under its line at `page` of what it holds. The rest of the card is
    /// as `back` has it: the exchange and page shown between the first
    /// exchange and the last, or none. Folding it again shows exactly that.
    Open {
        open: usize,
        page: usize,
        back: Option<(usize, usize)>,
    },
}

/// A turn that ended, and its card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnCard {
    pub message_id: String,
    /// The person's messages before the turn in the log, which finds it.
    pub ordinal: usize,
    pub view: TurnView,
    /// The card entity behind it, changed through CardKit; none for a card
    /// sent as a message, which is edited instead.
    #[serde(default)]
    pub card_id: Option<String>,
    /// The last change's number: each change to an entity counts up.
    #[serde(default)]
    pub sequence: u64,
    /// Where its entries start in the log and how many it holds. More than
    /// one card can follow the same message (a turn, then a recap Claude
    /// Code wrote after it); none for a card remembered before this was.
    #[serde(default)]
    pub at: Option<usize>,
    #[serde(default)]
    pub len: Option<usize>,
    /// The session whose log it shows, once the topic went on to another
    /// (a `/clear`); none while that is the topic's own.
    #[serde(default)]
    pub session: Option<String>,
}

/// How many ended turns keep their card's buttons working.
pub const TURN_CARDS_KEPT: usize = 200;

/// The card showing a resumed session's earlier conversation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryCard {
    pub message_id: String,
    /// Where the earlier conversation ends in the log, in bytes.
    pub upto: u64,
    /// The session was working when it was resumed: the turn under way
    /// shows live, not here.
    pub before_turn: bool,
    /// The exchange and page the card shows between its first and last
    /// exchange; none while folded.
    pub spot: Option<(usize, HistoryPage)>,
    /// The session whose log it shows, once the topic went on to another
    /// (a `/clear`); none while that is the topic's own.
    #[serde(default)]
    pub session: Option<String>,
}

/// A card showing Claude Code's `/btw` panel, and what it showed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SideCard {
    pub message_id: String,
    /// The question it was for, which tells this panel from the next one.
    pub question: String,
    pub text: String,
}

/// A card showing a dialog, and the dialog as the screen showed it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DialogCard {
    pub message_id: String,
    pub text: String,
}

/// A turn shown while it runs: its entries so far and the line Claude Code
/// draws over its input box, in cards that are changed in place, and hold
/// the turn as the log has it once it ends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Live {
    /// Where the turn starts among the log's entries.
    pub at: usize,
    /// Which of the topic's live turns this is.
    pub serial: u64,
    /// The cards showing it, in order.
    pub cards: Vec<LiveCard>,
    /// Changes were refused time after time: the turn is posted anew once
    /// it ends.
    #[serde(default)]
    pub stuck: bool,
    /// Changes refused in a row so far; one that goes through clears it.
    #[serde(default)]
    pub refusals: u32,
    /// The person's messages before the turn in the log.
    #[serde(default)]
    pub ordinal: usize,
    #[serde(default)]
    pub view: TurnView,
    /// The last change's number for the card entity, if the card is one.
    #[serde(default)]
    pub sequence: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveCard {
    pub message_id: String,
    /// What the card holds, hashed, to change it only when it differs.
    pub hash: u64,
    /// The card entity behind it (CardKit), which takes many changes and
    /// streams; none when it was sent as a plain card message.
    #[serde(default)]
    pub card_id: Option<String>,
}

impl Topic {
    pub fn new(
        chat_id: &str,
        thread_id: Option<String>,
        session_id: &str,
        cwd: Option<&str>,
    ) -> Self {
        Topic {
            chat_id: chat_id.to_string(),
            thread_id,
            session_id: session_id.to_string(),
            cwd: cwd.map(str::to_string),
            waiting: None,
            pane: None,
            adopted: false,
            shown: 0,
            reader: *crate::transcript::READER,
            shown_at: 0,
            caught_up: false,
            outbox: Outbox::default(),
            from_topic: BTreeSet::new(),
            dialog: None,
            dialog_card: None,
            side_card: None,
            live: None,
            live_turns: 0,
            moves: 0,
            history: None,
            turn_cards: Vec::new(),
            held_quote: None,
            shared: false,
            marks: Vec::new(),
            thread_upto: None,
        }
    }
}

impl State {
    /// True the first time `message_id` is seen; remembers it.
    pub fn first_time(&mut self, message_id: &str) -> bool {
        if self.handled.iter().any(|id| id == message_id) {
            return false;
        }
        self.handled.push_back(message_id.to_string());
        while self.handled.len() > HANDLED {
            self.handled.pop_front();
        }
        true
    }
}

pub struct Store {
    path: PathBuf,
}

impl Store {
    pub fn new(dir: &Path) -> Self {
        Store {
            path: dir.join("state.json"),
        }
    }

    pub fn load(&self) -> Result<State> {
        match std::fs::read_to_string(&self.path) {
            Ok(text) => serde_json::from_str(&text)
                .with_context(|| format!("reading {}", self.path.display())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(State::default()),
            Err(error) => Err(error).with_context(|| format!("reading {}", self.path.display())),
        }
    }

    pub fn save(&self, state: &State) -> Result<()> {
        let dir = self.path.parent().context("state path has no folder")?;
        std::fs::create_dir_all(dir)?;
        let temporary = self.path.with_extension("json.new");
        std::fs::write(&temporary, serde_json::to_vec_pretty(state)?)
            .with_context(|| format!("writing {}", temporary.display()))?;
        std::fs::rename(&temporary, &self.path)
            .with_context(|| format!("replacing {}", self.path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_handled_messages_up_to_a_limit() {
        let mut state = State::default();
        assert!(state.first_time("om_1"));
        assert!(!state.first_time("om_1"));
        for n in 0..HANDLED {
            state.first_time(&format!("om_x{n}"));
        }
        assert!(state.first_time("om_1"), "the oldest ids are let go");
    }

    /// Cards already posted ask for the views they were drawn with, and the
    /// saved state holds them: every form ever written still reads.
    #[test]
    fn every_turn_view_ever_saved_still_reads() {
        let read = |json: &str| serde_json::from_str::<TurnView>(json).unwrap();
        assert_eq!(read(r#""Main""#), TurnView::Main);
        assert_eq!(read(r#"{"MainPage":2}"#), TurnView::MainPage(2));
        assert_eq!(read(r#"{"Output":3}"#), TurnView::Output(3));
        let open = TurnView::Open {
            at: 7,
            page: 1,
            back: Some(2),
            alone: true,
        };
        assert_eq!(
            read(r#"{"Open":{"at":7,"page":1,"back":2,"alone":true}}"#),
            open
        );
        let open = TurnView::Open {
            at: 7,
            page: 1,
            back: Some(2),
            alone: false,
        };
        assert_eq!(read(r#"{"Open":{"at":7,"page":1,"back":2}}"#), open);
        assert_eq!(read(&serde_json::to_string(&open).unwrap()), open);
        let plain = TurnView::Open {
            at: 7,
            page: 0,
            back: None,
            alone: false,
        };
        assert_eq!(read(r#"{"Open":{"at":7,"page":0,"back":null}}"#), plain);
    }

    #[test]
    fn saves_and_loads() {
        let dir = std::env::temp_dir().join(format!("feishu-bridge-state-{}", std::process::id()));
        let store = Store::new(&dir);
        assert_eq!(store.load().unwrap(), State::default());
        let mut state = State::default();
        state
            .groups
            .insert("oc_1".into(), Group { cwd: "/src".into() });
        let mut topic = Topic::new("oc_1", Some("omt_1".into()), "ABC", Some("/src"));
        topic.shown = 3;
        state.topics.insert("om_root".into(), topic);
        let mut early = Topic::new("oc_1", None, "DEF", None);
        early.waiting = Some(Waiting {
            message_id: "om_2".into(),
            text: "fix it".into(),
        });
        state.topics.insert("om_early".into(), early);
        state.released.insert("om_before".into());
        state.first_time("om_1");
        store.save(&state).unwrap();
        let back = store.load().unwrap();
        assert_eq!(back, state);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn reads_what_the_first_version_wrote() {
        let old = r#"{"groups":{},"pending":{},"handled":[],"topics":{"om_r":
            {"chat_id":"oc_1","thread_id":null,"session_id":"S","cwd":"/src"}}}"#;
        let state: State = serde_json::from_str(old).unwrap();
        assert_eq!(state.topics["om_r"].cwd.as_deref(), Some("/src"));
        assert!(state.released.is_empty());
    }
}
