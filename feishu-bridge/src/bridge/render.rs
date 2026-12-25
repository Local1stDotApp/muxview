//! A session's turns as Feishu messages.
//!
//! Nothing in the log is left out: at most it is folded. The group sees
//! what the agent said and its thinking where it happened, both whole, as
//! Claude Code prints them. Each run of tool calls is one line, worded like
//! the CLI's own (`Read 3 files, ran 2 shell commands`). What the line
//! folds (every call's input and output) is not in the card: a tap on the
//! line asks the bridge for it, and the card then shows it a page at a
//! time, so a card's 30 KB goes to the turn's words. A turn goes out as one
//! card in JSON 2.0, and a cut never lands inside a code block.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, SystemTime};

use chrono::{DateTime, Local, TimeZone};
use serde_json::Value;

use crate::lark::content;
use crate::state::{HistoryPage, TurnView};
use crate::transcript::{ADVISOR_DECLINED, Entry, EntryKind, time};
use muxview_core::{
    ClaudeScreensBackground, ClaudeScreensStep, ClaudeScreensWorkflowState, SessionTranscriptAgent,
    SessionTranscriptScanner, TranscriptFold,
};

/// What the core names a call to Claude Code's web-fetch agent.
const WEB_FETCH_NAME: &str = SessionTranscriptScanner::WEB_FETCH_NAME;

/// How much Markdown goes into one element. A card holds a few of them
/// within Feishu's 30 KB, counted after JSON escaping.
pub const PART_TEXT: usize = 12 * 1024;
/// What one card may weigh, as JSON: room is left under Feishu's 30 KB.
#[cfg(test)]
pub const CARD_WEIGHT: usize = 24 * 1024;
/// Thinking up to this long, in one plain paragraph, shows as one grey line.
const INLINE_THINKING: usize = 400;

/// The cards that show a run of the agent's entries, in order. Empty when
/// the run has nothing to show.
#[cfg(test)]
pub fn turn_cards(run: &[Entry]) -> Vec<Value> {
    pack(main_elements(run, &Progress::Ended, PART_TEXT, &|_| None))
}

/// `card` in or out of streaming mode, as a card entity takes it: while a
/// turn runs, the card streams, and its preview reads "[生成中...]".
pub fn streaming(card: &Value, on: bool) -> Value {
    let mut card = card.clone();
    card["config"]["streaming_mode"] = Value::Bool(on);
    card
}

/// The lines Claude Code keeps over its input box while it works
/// (`✽ Processing… (2m 5s · ↓ 9.2k tokens)`), in grey, for the foot of
/// the turn's card. The spinning mark keeps a slot of its own, as it keeps
/// a cell in the terminal, so the words beside it hold still whichever
/// frame it shows; the lines under it start where its words do.
pub fn working_tail(working: &[String]) -> Vec<Value> {
    let grey = |line: &str| format!("<font color='grey'>{}</font>", escape(line));
    let Some((first, rest)) = working.split_first() else {
        return Vec::new();
    };
    let mut chars = first.chars();
    let mark = chars.next().filter(|c| !c.is_alphanumeric());
    let words = chars.as_str();
    let (Some(mark), Some(words)) = (mark, words.strip_prefix(' ')) else {
        let lines: Vec<String> = working.iter().map(|line| grey(line)).collect();
        return vec![content::markdown(&lines.join("\n"))];
    };
    let mut lines = vec![grey(words.trim_start())];
    lines.extend(rest.iter().map(|line| grey(line)));
    vec![content::slotted(
        &grey(&mark.to_string()),
        &lines.join("\n"),
    )]
}

/// The step Claude Code's screen shows as under way, for the foot of a
/// turn's card, over the working line: its line behind the grey dot of a
/// step that runs (drawn always; the terminal blinks it), and the lines
/// under it as the terminal words them ("⎿ $ cargo test (7s)").
pub fn step_tail(step: &ClaudeScreensStep) -> Vec<Value> {
    let mut lines = vec![format!("{} {}", dot("grey"), escape(&step.title))];
    lines.extend(
        step.under
            .iter()
            .map(|line| format!("<font color='grey'>{}</font>", escape(line))),
    );
    vec![content::markdown(&lines.join("\n"))]
}

/// What runs in the background, as Claude Code lists it under its input box,
/// for the foot of a turn's card, under the working line: an agent with what
/// it is doing, a workflow with its bar and how far it has got. The mark
/// before a workflow takes the terminal's colour once it has ended or
/// something in it failed; a sign after it says so without the colour. The
/// bar has half the terminal's cells, to leave a phone room for the rest.
pub fn background_tail(work: &ClaudeScreensBackground) -> Vec<Value> {
    let colored = |color: &str, text: &str| match text {
        "" => String::new(),
        text => format!("<font color='{color}'>{}</font>", escape(text)),
    };
    let joined = |parts: &[&str], by: &str| {
        let said: Vec<&str> = parts.iter().copied().filter(|p| !p.is_empty()).collect();
        said.join(by)
    };
    let mut rows: Vec<String> = Vec::new();
    for agent in &work.agents {
        let said = joined(&[&agent.name, &agent.activity, &agent.stats], " · ");
        rows.push(colored("grey", &format!("◯ {said}")));
    }
    if work.more_agents > 0 {
        rows.push(colored("grey", &format!("↓ {} more", work.more_agents)));
    }
    for workflow in &work.workflows {
        let (color, sign) = match workflow.state {
            ClaudeScreensWorkflowState::Running => ("grey", ""),
            ClaudeScreensWorkflowState::Completed => ("green", "✓"),
            ClaudeScreensWorkflowState::Failed => ("red", "!"),
        };
        let done = (workflow.percent.clamp(0, 100) / 10) as usize;
        let bar = "▰".repeat(done) + &colored("grey", &"▱".repeat(10 - done));
        let row = [
            &colored(color, "◯"),
            &colored("grey", &workflow.name),
            &bar,
            &colored("grey", &workflow.stats),
            &colored(color, sign),
        ];
        rows.push(joined(&row.map(String::as_str), " "));
    }
    if rows.is_empty() {
        return Vec::new();
    }
    vec![content::markdown(&rows.join("\n"))]
}

/// Whether the step the screen shows as under way is the last call in the
/// turn's log, so the card draws it from the log and not a second time. A
/// fetch is not that call: it runs on a line of its own, beside the other
/// steps, and [`is_logged_fetch`] finds it by its address.
///
/// Claude Code 2.1.333 writes a call when it ends, with its result, so a
/// log that ends in the model's words or the owner's has no part of the
/// step. One that ends in a call or its result leaves two readings: that
/// call, still drawn as the last step (or logged while it runs, as 2.1.334
/// does for some calls), or a new call after it. The step is the logged call when
/// it says what that call was doing (`doing`), or shows what it was given;
/// unsure, it counts as another and is shown, a repeat sooner than a loss.
pub fn is_last_call(run: &[Entry], doing: Option<&str>, step: &ClaudeScreensStep) -> bool {
    // A thought or a note after the call is printed after it on the screen
    // too, so a step the screen shows under those is a later one.
    let ends_in_a_call = run.last().is_some_and(|last| {
        matches!(
            last.kind,
            EntryKind::Tool { .. } | EntryKind::ToolResult { .. }
        )
    });
    let call = run
        .iter()
        .rev()
        .find(|entry| matches!(entry.kind, EntryKind::Tool { .. }) && !is_fetch(entry))
        .filter(|_| ends_in_a_call);
    let Some(Entry {
        kind: EntryKind::Tool { name },
        text,
        ..
    }) = call
    else {
        return false;
    };
    let squeezed = |text: &str| -> String { text.chars().filter(|c| !c.is_whitespace()).collect() };
    if let Some(doing) = doing.map(squeezed).filter(|doing| !doing.is_empty()) {
        return squeezed(&step.title).starts_with(&doing);
    }
    let given: Vec<char> = squeezed(title_input(name, text)).chars().collect();
    if given.is_empty() {
        return false;
    }
    let shown: Vec<char> = squeezed(&format!("{} {}", step.title, step.under.join(" ")))
        .chars()
        .collect();
    shows_given(&shown, &given)
}

/// Whether a step shows the call that was `given` (both squeezed): its first
/// or last 24 characters are there, and from them the screen goes on as the
/// call does until the call's input ends, the screen cuts it short (`…`), the
/// step ends, or the screen closes what it shows of it (`)`, ` · `). Calls
/// often start alike, as with a `cd` into the same folder, and Claude Code
/// writes a call to the log only once it has ended: a step that only starts
/// like the log's last call is a later one still running.
fn shows_given(seen: &[char], given: &[char]) -> bool {
    const SHOWN: usize = 24;
    let head = &given[..given.len().min(SHOWN)];
    let foot_start = given.len() - given.len().min(SHOWN);
    let foot = &given[foot_start..];
    let at = |needle: &[char]| -> Vec<usize> {
        if needle.len() > seen.len() {
            return Vec::new();
        }
        (0..=seen.len() - needle.len())
            .filter(|&start| seen[start..].starts_with(needle))
            .collect()
    };
    for start in at(head) {
        let agree = seen[start..]
            .iter()
            .zip(given)
            .take_while(|(a, b)| a == b)
            .count();
        let next = seen.get(start + agree);
        if agree == given.len() || next.is_none_or(|next| ['…', ')', '·'].contains(next)) {
            return true;
        }
    }
    for start in at(foot) {
        let agree = seen[..start]
            .iter()
            .rev()
            .zip(given[..foot_start].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        let before = start.checked_sub(agree + 1).map(|index| seen[index]);
        if agree == foot_start || before.is_none_or(|before| ['…', '(', '$'].contains(&before)) {
            return true;
        }
    }
    false
}

/// Whether a step the screen shows is a fetch ("Fetch(https://…)").
pub fn is_fetch_step(step: &ClaudeScreensStep) -> bool {
    step.title
        .strip_prefix(WEB_FETCH_NAME)
        .is_some_and(|rest| rest.starts_with('('))
}

/// Whether a step the screen shows is a fetch the turn's log holds
/// ("Fetch(https://…)"), which the card draws from the log, as it runs and
/// once it has come back.
pub fn is_logged_fetch(run: &[Entry], step: &ClaudeScreensStep) -> bool {
    let squeezed = |text: &str| -> String { text.chars().filter(|c| !c.is_whitespace()).collect() };
    let shown = squeezed(&step.title);
    let Some(address) = shown
        .strip_prefix(WEB_FETCH_NAME)
        .and_then(|rest| rest.strip_prefix('('))
    else {
        return false;
    };
    run.iter().filter(|entry| is_fetch(entry)).any(|fetch| {
        let url = squeezed(title_input(WEB_FETCH_NAME, &fetch.text));
        !url.is_empty() && address.starts_with(&format!("{url})"))
    })
}

/// Whether a turn's card shows it under way, and if so what the call under
/// way is doing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Progress {
    /// The turn is over: nothing in it runs.
    Ended,
    /// The turn runs.
    Running { call: Underway },
}

impl Progress {
    fn running(&self) -> bool {
        matches!(self, Progress::Running { .. })
    }
}

/// The latest call, while it may still run: what Claude Code says it is
/// doing ("Waiting for emulator boot and checking installed app") and how
/// long it has run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Underway {
    pub doing: Option<String>,
    pub elapsed: Option<Duration>,
    /// The log's last call has ended: the step under way is another, which
    /// the screen shows and the log does not hold yet.
    pub ended: bool,
    /// The screen draws the log's last call as its step, and `doing` is the
    /// screen's own line for it. Claude Code keeps a call there, behind its
    /// grey dot with the call under it, until something follows it: while
    /// it runs, and after it has ended, while the model thinks.
    pub shown: bool,
}

/// The dot Claude Code sets before a call (`●`), in `color`.
fn dot(color: &str) -> String {
    format!("<font color='{color}'>●</font>")
}

/// Shell tools, and those Claude Code folds in without a word. A run of
/// nothing else, with a call under way, reads as what that call is doing.
const QUIET_TOOLS: &[&str] = &[
    "Bash",
    "PowerShell",
    "TodoWrite",
    "TaskCreate",
    "TaskGet",
    "TaskUpdate",
    "TaskList",
    "ToolSearch",
];

/// Tools whose calls fold into a run's one line ("Read 3 files, ran 2 shell
/// commands"), with calls to tool servers (`mcp__…`). Claude Code folds
/// searches, reads, listings, shell commands and server calls, and folds in
/// its task list and tool search without a word. Edits and agents fold here
/// too, named in the run's line.
const FOLDED_TOOLS: &[&str] = &[
    "Read",
    "Grep",
    "Glob",
    "LS",
    "Bash",
    "PowerShell",
    "Edit",
    "MultiEdit",
    "Write",
    "NotebookEdit",
    "Task",
    "Agent",
    "TodoWrite",
    "TaskCreate",
    "TaskGet",
    "TaskUpdate",
    "TaskList",
    "ToolSearch",
];

/// A call Claude Code draws on a line of its own, never in a folded run of
/// tools: the advisor, a skill, a wait for background work, and every other
/// tool it doesn't fold ("● Skill(android-ad-device-testing)").
fn stands_alone(entry: &Entry) -> bool {
    matches!(&entry.kind, EntryKind::Tool { name }
        if !name.starts_with("mcp__") && !FOLDED_TOOLS.contains(&name.as_str()))
}

/// A call to Claude Code's web-fetch agent, which it draws as a fetch.
fn is_fetch(entry: &Entry) -> bool {
    matches!(&entry.kind, EntryKind::Tool { name } if name == WEB_FETCH_NAME)
}

fn is_call_or_result(entry: &Entry) -> bool {
    matches!(
        entry.kind,
        EntryKind::Tool { .. } | EntryKind::ToolResult { .. }
    )
}

/// Which result came of which call, by the call's id in the log: calls
/// made together end in any order, and the log writes each result as its
/// call ends, so a result need not follow its call.
#[derive(Default)]
struct Pairs {
    /// Where each call's result is.
    results: HashMap<usize, usize>,
    /// Where each result's call is.
    calls: HashMap<usize, usize>,
}

impl Pairs {
    fn of(run: &[Entry]) -> Self {
        let mut pairs = Pairs::default();
        let mut waiting: HashMap<&str, usize> = HashMap::new();
        for (index, entry) in run.iter().enumerate() {
            let Some(id) = entry.call.as_deref() else {
                continue;
            };
            match entry.kind {
                EntryKind::Tool { .. } => {
                    waiting.insert(id, index);
                }
                EntryKind::ToolResult { .. } => {
                    if let Some(call) = waiting.remove(id) {
                        pairs.results.insert(call, index);
                        pairs.calls.insert(index, call);
                    }
                }
                _ => {}
            }
        }
        pairs
    }

    /// Whether the entry at `index` is a result shown with its call.
    fn is_paired_result(&self, index: usize) -> bool {
        self.calls.contains_key(&index)
    }
}

/// The call at `index` stands on its own line: one Claude Code doesn't
/// fold. One of a batch of calls made together does too when the log pairs
/// it with its result; without its result it stands alone only while
/// nothing but calls follows it, as one that ended with no output leaves
/// none. An entry without its call's id (a log read before they were kept)
/// stands alone only outside a batch, next to its result, so a result never
/// shows under the wrong call.
fn alone_at(run: &[Entry], pairs: &Pairs, index: usize) -> bool {
    if !stands_alone(&run[index]) {
        return false;
    }
    if run[index].call.is_some() {
        return pairs.results.contains_key(&index)
            || run[index + 1..].iter().all(is_call_or_result);
    }
    let after_call = index > 0 && matches!(run[index - 1].kind, EntryKind::Tool { .. });
    let next_is_result = run
        .get(index + 1)
        .is_none_or(|next| matches!(next.kind, EntryKind::ToolResult { .. }));
    !after_call && next_is_result
}

fn is_advisor(entry: &Entry) -> bool {
    matches!(&entry.kind, EntryKind::Tool { name } if name == "advisor")
}

/// What came of the call at `index`, if it has come, and where the entries
/// after it start: after its result too, when that follows it. A result
/// further on is passed over where it stands.
fn result_at<'a>(run: &'a [Entry], pairs: &Pairs, index: usize) -> (Option<&'a Entry>, usize) {
    if let Some(&at) = pairs.results.get(&index) {
        let next = if at == index + 1 { at + 1 } else { index + 1 };
        return (Some(&run[at]), next);
    }
    if run[index].call.is_some() {
        return (None, index + 1);
    }
    match run.get(index + 1) {
        Some(
            result @ Entry {
                kind: EntryKind::ToolResult { .. },
                ..
            },
        ) => (Some(result), index + 2),
        _ => (None, index + 1),
    }
}

/// The calls of the run of tools from `start` to `end`, each followed by
/// what came of it, wherever the log has that; a result whose call stands
/// on a line of its own is left out. Entries without ids stay as the log
/// has them.
fn run_entries<'a>(run: &'a [Entry], pairs: &Pairs, start: usize, end: usize) -> Cow<'a, [Entry]> {
    let in_place = (start..end).all(|index| {
        pairs.results.get(&index).is_none_or(|&at| at == index + 1)
            && pairs
                .calls
                .get(&index)
                .is_none_or(|&call| call + 1 == index && call >= start)
    });
    if in_place {
        return Cow::Borrowed(&run[start..end]);
    }
    let mut entries = Vec::new();
    for index in start..end {
        if pairs.is_paired_result(index) {
            continue;
        }
        entries.push(run[index].clone());
        if let Some(&at) = pairs.results.get(&index) {
            entries.push(run[at].clone());
        }
    }
    Cow::Owned(entries)
}

/// A call on a line of its own, as Claude Code draws it: its dot, its name
/// and what it was given ("Skill(android-ad-device-testing)"), and under it
/// what came of it ("⎿ Loaded skill"); the advisor reads "Advising using
/// Fable 5.2", a wait for background work "Waiting for background work…"
/// and then "Waited for background work" (`running`: while the turn
/// runs). The dot is grey until the call is done, then green, or red when it
/// failed. Also the whole output when the line shows only its first line.
fn row_markdown(call: &Entry, result: Option<&Entry>, running: bool) -> (String, Option<String>) {
    let EntryKind::Tool { name } = &call.kind else {
        return (String::new(), None);
    };
    let failed = matches!(
        result,
        Some(Entry {
            kind: EntryKind::ToolResult { failed: true },
            ..
        })
    );
    let mark = match result {
        Some(_) if failed => dot("red"),
        Some(_) => dot("green"),
        None => dot("grey"),
    };
    let grey = |line: &str| format!("<font color='grey'>{line}</font>");
    let mut text = mark;
    let mut said = result
        .map(|r| r.text.as_str())
        .filter(|t| !t.trim().is_empty());
    match name.as_str() {
        "advisor" => {
            text.push_str(" **Advising**");
            if !call.text.is_empty() {
                text.push_str(&format!(
                    " {}",
                    grey(&format!("using {}", escape(&call.text)))
                ));
            }
            if let Some(said) = said {
                let line = escape(said);
                text.push('\n');
                text.push_str(&if failed {
                    format!("<font color='red'>⎿ {line}</font>")
                } else if said == ADVISOR_DECLINED {
                    format!("<font color='orange'>⎿ {line}</font>")
                } else {
                    grey(&format!("⎿ ✓ {line}"))
                });
            }
            return (text, None);
        }
        // The web-fetch agent's line, as Claude Code draws it: the address,
        // then "Fetching…" while it runs, "Received 5.5KB" once back. The
        // agent's report opens from the line, as ctrl+o shows it.
        name if name == WEB_FETCH_NAME => {
            let input = SessionTranscriptScanner::one_line(title_input(name, &call.text));
            text.push_str(&format!(" **{}**", escape(name)));
            if !input.is_empty() {
                text.push_str(&format!("({})", escape(&input)));
            }
            match said {
                None if running => {
                    text.push('\n');
                    text.push_str(&grey("⎿ Fetching…"));
                    return (text, None);
                }
                Some(said) if !failed => {
                    let mut lines = said.lines();
                    let first = SessionTranscriptScanner::clipped(
                        lines.next().unwrap_or(""),
                        PREVIEW_LINE as i32,
                    );
                    text.push('\n');
                    text.push_str(&grey(&format!("⎿ {}", escape(&first))));
                    let whole = (lines.next().is_some()).then(|| said.to_owned());
                    return (text, whole);
                }
                _ => {}
            }
        }
        "Yield" => {
            let words = if result.is_none() && running {
                "Waiting for background work…"
            } else {
                "Waited for background work"
            };
            text.push_str(&format!(" **{words}**"));
            // What it says is for the model; the screen shows nothing more.
            if !failed {
                said = None;
            }
        }
        _ => {
            let input = SessionTranscriptScanner::one_line(title_input(name, &call.text));
            text.push_str(&format!(" **{}**", escape(name)));
            if !input.is_empty() {
                text.push_str(&format!("({})", escape(&input)));
            }
            if name == "Skill" && !failed && said.is_some_and(|s| s.starts_with("Launching skill:"))
            {
                text.push('\n');
                text.push_str(&grey("⎿ Loaded skill"));
                return (text, None);
            }
        }
    }
    let Some(said) = said else {
        return (text, None);
    };
    let mut lines = said.lines();
    let first = SessionTranscriptScanner::clipped(lines.next().unwrap_or(""), PREVIEW_LINE as i32);
    let more = lines.count();
    text.push('\n');
    text.push_str(&if failed {
        format!("<font color='red'>⎿ {}</font>", escape(&first))
    } else {
        grey(&format!("⎿ {}", escape(&first)))
    });
    if more > 0 {
        text.push('\n');
        text.push_str(&grey(&format!("… +{more} lines")));
    }
    let whole = (more > 0 || first.len() < said.trim_end().len()).then(|| said.to_owned());
    (text, whole)
}

/// The same, as plain Markdown, for a `post` when a card is refused.
pub fn live_markdown(run: &[Entry], working: &[String]) -> String {
    let mut text = turn_markdown(run);
    if !working.is_empty() {
        if !text.is_empty() {
            text.push_str("\n\n");
        }
        text.push_str(&escape(&working.join("\n")));
    }
    text
}

/// Elements into cards, each under [`CARD_WEIGHT`]. A card's elements stay
/// in it as later ones are added, so a turn that grows changes only its
/// last cards.
#[cfg(test)]
fn pack(elements: Vec<Value>) -> Vec<Value> {
    let mut cards = Vec::new();
    let mut elements_in_card: Vec<Value> = Vec::new();
    let mut weight = 0;
    for element in elements {
        let size = element.to_string().len();
        if weight + size > CARD_WEIGHT && !elements_in_card.is_empty() {
            cards.push(content::card(std::mem::take(&mut elements_in_card)));
            weight = 0;
        }
        weight += size;
        elements_in_card.push(element);
    }
    if !elements_in_card.is_empty() {
        cards.push(content::card(elements_in_card));
    }
    cards
}

/// The card elements of an entry that is words (an answer, a thought, a
/// note, a turn's last line), with no element holding more than `part`
/// bytes of Markdown. Calls, their output and a compaction's summary are
/// folded to a line instead (see [`main_elements`]).
fn words(entry: &Entry, part: usize) -> Vec<Value> {
    let split = |text: &str| -> Vec<Value> {
        split_markdown(text, part)
            .iter()
            .map(|p| content::markdown(p))
            .collect()
    };
    match &entry.kind {
        EntryKind::Assistant => split(&entry.text),
        EntryKind::Thinking => thinking(&entry.text, part),
        EntryKind::Note => split(&marked(entry.mark.as_deref(), &entry.text)),
        EntryKind::Turn { at_millis } => vec![content::markdown(&format!(
            "<font color='grey'>{}</font>",
            escape(&turn_line(&entry.text, at_millis.and_then(time)))
        ))],
        // The person's messages are posted on their own (see `desk_message`).
        EntryKind::User
        | EntryKind::Tool { .. }
        | EntryKind::ToolResult { .. }
        | EntryKind::Compacted { .. } => Vec::new(),
    }
}

/// The mark after a line that opens when tapped.
const OPENS: &str = " <font color='grey'>›</font>";
/// The mark after a line that is open, and folds again when tapped.
const FOLDS: &str = " <font color='grey'>∨</font>";

/// The line of a fold that is open: the same line, marked as open, and a
/// tap on it folds it again (`close`).
fn opened(line: &Value, close: Value) -> Value {
    let text = line["elements"][0]["content"].as_str().unwrap_or_default();
    content::tappable(&text.replacen(OPENS, FOLDS, 1), close)
}

/// Where the line that asks for `wanted` is among a card's elements.
fn line_asking(elements: &[Value], wanted: impl Fn(&Value) -> bool) -> Option<usize> {
    elements.iter().position(|element| {
        element["tag"] == "interactive_container" && wanted(&element["behaviors"][0]["value"])
    })
}

/// The folds of a run, as the main view draws them: where each one's line
/// starts among the entries, and where what it holds ends. A run of tools,
/// a call that stands alone, a compaction. An advisor's call is no fold:
/// its advice is encrypted, and its line shows all there is.
fn folds(run: &[Entry]) -> BTreeMap<usize, usize> {
    let pairs = Pairs::of(run);
    let mut folds = BTreeMap::new();
    let mut index = 0;
    while index < run.len() {
        let next = match run[index].kind {
            // It shows with its call.
            EntryKind::ToolResult { .. } if pairs.is_paired_result(index) => index + 1,
            EntryKind::Tool { .. } if alone_at(run, &pairs, index) => {
                let next = result_at(run, &pairs, index).1;
                if !is_advisor(&run[index]) {
                    folds.insert(index, next);
                }
                next
            }
            EntryKind::Tool { .. } | EntryKind::ToolResult { .. } => {
                let end = tool_run_end(run, &pairs, index);
                folds.insert(index, end);
                end
            }
            EntryKind::Compacted { .. } => {
                folds.insert(index, index + 1);
                index + 1
            }
            _ => index + 1,
        };
        index = next;
    }
    folds
}

/// What a fold holds, whole, as the detailed view (ctrl+o) shows it: every
/// call with what it was given and what came of it, or a compaction's
/// summary. It is read only when the fold is tapped.
fn held(run: &[Entry], pairs: &Pairs, start: usize, end: usize) -> String {
    match run[start].kind {
        EntryKind::Compacted { .. } => run[start].text.clone(),
        _ => tools_text(&run_entries(run, pairs, start, end)),
    }
}

/// A line standing for what is folded behind it (a run of tools, a call's
/// whole output, a compaction's summary). None of that is in the card: a
/// tap asks for it (`open`), and the card then shows it. The mark that says
/// so follows the line's first row. With nothing to open, a plain line.
fn fold(line: &str, open: Option<Value>) -> Value {
    let Some(open) = open else {
        return content::markdown(line);
    };
    let marked = match line.split_once('\n') {
        Some((first, rest)) => format!("{first}{OPENS}\n{rest}"),
        None => format!("{line}{OPENS}"),
    };
    content::tappable(&marked, open)
}

/// What a compaction's line reads.
fn compacted_title(automatic: bool) -> &'static str {
    if automatic {
        "Conversation compacted (automatically)"
    } else {
        "Conversation compacted"
    }
}

/// Thinking, whole and never folded: Claude Code prints each thought in
/// full, like a reply. A short plain one is a grey line; a longer one is its
/// Markdown under a grey label, over as many elements as it takes.
fn thinking(text: &str, part: usize) -> Vec<Value> {
    let text = text.trim();
    let plain =
        !text.contains("```") && !text.contains('\n') && !text.contains('*') && !text.contains('<');
    if text.len() <= INLINE_THINKING && plain {
        return vec![content::markdown(&format!(
            "<font color='grey'>*{text}*</font>"
        ))];
    }
    let mut elements = vec![content::markdown("<font color='grey'>Thinking</font>")];
    elements.extend(
        split_markdown(text, part)
            .iter()
            .map(|p| content::markdown(p)),
    );
    elements
}

/// Where the run of tool calls from `start` ends: at the first entry that
/// is neither a call nor its output, or at a call that stands on a line of
/// its own.
fn tool_run_end(run: &[Entry], pairs: &Pairs, start: usize) -> usize {
    (start + 1..run.len())
        .find(|&index| alone_at(run, pairs, index) || !is_call_or_result(&run[index]))
        .unwrap_or(run.len())
}

/// A folded run's title, as the CLI words it (the core's summary of a
/// Claude Code run), and how many calls failed.
fn tools_title(run: &[Entry]) -> String {
    let mut title = TranscriptFold::summary(run, SessionTranscriptAgent::ClaudeCode, false);
    let failed = TranscriptFold::failed_count(run);
    if failed > 0 {
        title.push_str(&format!(" · {failed} failed"));
    }
    title
}

/// What a call's line shows of its input: all of it, on one line, but for
/// what Claude Code's detailed view adds, a Fetch's or an agent's prompt, a
/// workflow's script, a monitor's command, which shows whole below the line.
fn title_input<'a>(name: &str, text: &'a str) -> &'a str {
    match name {
        "WebFetch" | "Agent" | "Task" | "Workflow" | "Monitor" | WEB_FETCH_NAME => {
            text.lines().next().unwrap_or("")
        }
        _ => text,
    }
}

/// A call's input whole, when its line can't show it all (a script, a file
/// written), to go under the line.
fn long_input(text: &str) -> Option<String> {
    let long = text.contains('\n')
        || text.chars().count() > SessionTranscriptScanner::ONE_LINE_LIMIT as usize;
    long.then(|| fenced(text))
}

/// Every call in a run: its input on a line, then its output.
fn tools_text(run: &[Entry]) -> String {
    let mut parts = Vec::new();
    for entry in run {
        match &entry.kind {
            EntryKind::Tool { name } => {
                let input = SessionTranscriptScanner::one_line(title_input(name, &entry.text));
                let call = if input.is_empty() {
                    name.clone()
                } else {
                    format!("{name}  {input}")
                };
                parts.push(format!("**{}**", escape(&call)));
                parts.extend(long_input(&entry.text));
            }
            EntryKind::ToolResult { failed } => {
                let label = if *failed { "Failed:\n" } else { "" };
                parts.push(format!("{label}{}", fenced(&entry.text)));
            }
            _ => {}
        }
    }
    parts.join("\n\n")
}

/// The same run as plain Markdown, for a `post` when a card is refused.
pub fn turn_markdown(run: &[Entry]) -> String {
    let pairs = Pairs::of(run);
    let mut parts = Vec::new();
    let mut index = 0;
    while index < run.len() {
        match &run[index].kind {
            EntryKind::ToolResult { .. } if pairs.is_paired_result(index) => {}
            EntryKind::Assistant => parts.push(run[index].text.clone()),
            EntryKind::Thinking => parts.push(quoted(&format!("Thinking: {}", run[index].text))),
            EntryKind::Tool { .. } if alone_at(run, &pairs, index) => {
                let (result, next) = result_at(run, &pairs, index);
                let (line, whole) = row_markdown(&run[index], result, false);
                parts.push(line);
                // A post has no line to tap: what opens in a card is here.
                parts.extend(long_input(&run[index].text));
                parts.extend(whole.map(|whole| fenced(&whole)));
                index = next;
                continue;
            }
            EntryKind::Tool { .. } | EntryKind::ToolResult { .. } => {
                let end = tool_run_end(run, &pairs, index);
                let tools = run_entries(run, &pairs, index, end);
                parts.push(format!(
                    "*{}*\n\n{}",
                    tools_title(&tools),
                    tools_text(&tools)
                ));
                index = end;
                continue;
            }
            EntryKind::Note => parts.push(marked(run[index].mark.as_deref(), &run[index].text)),
            EntryKind::Turn { at_millis } => parts.push(escape(&turn_line(
                &run[index].text,
                at_millis.and_then(time),
            ))),
            EntryKind::Compacted { .. } => parts.push(format!(
                "*Conversation compacted*\n\n{}",
                quoted(&run[index].text)
            )),
            EntryKind::User => {}
        }
        index += 1;
    }
    parts.join("\n\n")
}

// ---- One turn, one card ---------------------------------------------------

/// What a turn's card may weigh, as JSON: Feishu takes 30 KB.
const TURN_WEIGHT: usize = 27 * 1024;
/// How many elements a card may hold, those inside panels and button rows
/// counted: Feishu takes 200 in a JSON 2.0 card.
const CARD_ELEMENTS: usize = 190;
/// How many elements one page of a card holds, beside what frames it.
const PAGE_ELEMENTS: usize = 150;

/// Elements and those inside them (a panel's, a row's columns'), as Feishu
/// counts them against its 200.
pub(crate) fn element_count(elements: &[Value]) -> usize {
    elements
        .iter()
        .map(|element| {
            let inner: usize = ["elements", "columns"]
                .iter()
                .filter_map(|key| element[*key].as_array())
                .map(|children| element_count(children))
                .sum();
            1 + inner
        })
        .sum()
}
/// How much of the whole output one page of the card holds.
const OUTPUT_PAGE: usize = 20 * 1024;
/// A preview line longer than this is cut, as the terminal cuts it.
const PREVIEW_LINE: usize = 200;
/// How much of the call under way the line under its run shows, as Claude
/// Code cuts it ("⎿ $ cargo test …").
const HINT_LINE: usize = 300;
/// The least room, as JSON, a card must have left for a fold to open under
/// its line; with less, the fold opens on its own.
const OPEN_ROOM: usize = 4 * 1024;
/// What the row of buttons under an open fold may weigh.
const OPEN_FRAME: usize = 1024;
/// An open fold this heavy ends with a button that folds it, so there is
/// no scrolling back up to its line.
const FOLD_BUTTON_FROM: usize = 3 * 1024;

/// A turn's one card: the turn as Claude Code's main view shows it (answers,
/// thinking and notes whole, each run of tools folded to its one line),
/// then `tail` (the working line, or a dialog with its buttons). What a
/// fold holds is not in the card. A tap on its line opens that fold, and
/// only that one, under the line: its calls and their whole output, as
/// ctrl+o shows them at the desk, a page at a time when it is long. A tap
/// on the open line folds it again, and the card is as it was. While the
/// turn runs (`progress`), the step under way wears a dot.
pub fn turn_card(
    root: &str,
    ordinal: usize,
    run: &[Entry],
    tail: Vec<Value>,
    view: TurnView,
    progress: &Progress,
) -> Value {
    let to = |to: TurnView| serde_json::json!({ "topic": root, "turn": ordinal, "view": to });
    // The card under an open fold, and the fold.
    let (base, open_at) = match view {
        TurnView::Open {
            at,
            page,
            back,
            alone,
        } => (
            back.map_or(TurnView::Main, TurnView::MainPage),
            Some((at, page, alone)),
        ),
        TurnView::Output(_) => (TurnView::Main, None),
        view => (view, None),
    };
    let back = match base {
        TurnView::MainPage(page) => Some(page),
        _ => None,
    };
    let folds = folds(run);
    let open = |index: usize| {
        folds.contains_key(&index).then(|| {
            to(TurnView::Open {
                at: index,
                page: 0,
                back,
                alone: false,
            })
        })
    };
    let whole = main_elements(run, progress, PART_TEXT, &open);
    let mut elements = base_elements(run, &whole, &tail, base, progress, &open, &to);
    // A card with no room for a fold says so on its lines: a tap on one
    // opens the fold in the card's place.
    if !Room::left(&elements, &tail, TURN_WEIGHT).holds_a_fold() {
        for element in &mut elements {
            if let Some(alone) = element.pointer_mut("/behaviors/0/value/view/Open/alone") {
                *alone = Value::Bool(true);
            }
        }
    }
    let fold = open_at.and_then(|(at, page, alone)| Some((at, *folds.get(&at)?, page, alone)));
    if let Some((at, end, page, alone)) = fold {
        let fold = OpenFold {
            asks: &|value| value["view"]["Open"]["at"] == at,
            text: &held(run, &Pairs::of(run), at, end),
            page,
            paged: &|page| {
                to(TurnView::Open {
                    at,
                    page,
                    back,
                    alone,
                })
            },
            close: to(base),
            // Opened under its line in a turn that has since filled the
            // card: the turn is what the card is for, so the fold yields.
            yields: !alone,
        };
        elements = fold.open_in(elements, &whole, TURN_WEIGHT, &tail);
    }
    elements.extend(tail);
    content::card(elements)
}

/// A fold to open in a card: the line that asks for it, what it holds, the
/// page of that to show, and what its buttons ask for.
struct OpenFold<'a> {
    /// Whether a line's tap asks for this fold.
    asks: &'a dyn Fn(&Value) -> bool,
    /// What it holds, whole.
    text: &'a str,
    page: usize,
    /// What asks for another page of it.
    paged: &'a dyn Fn(usize) -> Value,
    /// What folds it again: the card as it was.
    close: Value,
    /// Whether it folds itself when the card has no room left for it,
    /// rather than take the card's place.
    yields: bool,
}

/// The room a card has left for an open fold.
struct Room {
    /// Bytes of JSON.
    weight: usize,
    /// Elements.
    most: usize,
}

impl Room {
    /// What `elements` and the `tail` after them leave of `limit`.
    fn left(elements: &[Value], tail: &[Value], limit: usize) -> Self {
        let weight = |elements: &[Value]| content::card(elements.to_vec()).to_string().len();
        Self {
            weight: limit.saturating_sub(weight(elements) + weight(tail) + OPEN_FRAME),
            most: CARD_ELEMENTS.saturating_sub(element_count(elements) + element_count(tail) + 6),
        }
    }

    fn holds_a_fold(&self) -> bool {
        self.weight >= OPEN_ROOM && self.most >= 2
    }
}

impl OpenFold<'_> {
    /// `elements` with the fold open under its line, in the room the rest
    /// of the card leaves: the card may weigh `limit` with `tail`, which
    /// follows the elements. With no room for it (the card's words fill it,
    /// or its line is on a page the card does not show, and is taken from
    /// `whole`), the fold opens on its own between "⋯" marks, and folding
    /// it brings the rest back. A fold that yields stays folded instead.
    fn open_in(
        &self,
        mut elements: Vec<Value>,
        whole: &[Value],
        limit: usize,
        tail: &[Value],
    ) -> Vec<Value> {
        let weight = |elements: &[Value]| content::card(elements.to_vec()).to_string().len();
        let left = Room::left(&elements, tail, limit);
        let (room, most) = (left.weight, left.most);
        let line = line_asking(&elements, self.asks).filter(|_| left.holds_a_fold());
        if line.is_none() && self.yields {
            return elements;
        }
        let in_place = line.and_then(|spot| {
            let shown = self.shown((room / 2).min(PART_TEXT), room, most);
            (weight(&shown) <= room + OPEN_FRAME).then_some((spot, shown))
        });
        match in_place {
            Some((spot, shown)) => {
                elements[spot] = opened(&elements[spot], self.close.clone());
                elements.splice(spot + 1..spot + 1, shown);
                elements
            }
            None => {
                let grey = "<font color='grey'>⋯</font>";
                let line = line_asking(whole, self.asks)
                    .map(|spot| opened(&whole[spot], self.close.clone()));
                let room = limit
                    .saturating_sub(weight(tail) + 2 * OPEN_FRAME)
                    .min(OUTPUT_PAGE);
                let mut alone = vec![content::markdown(grey)];
                alone.extend(line);
                alone.extend(self.shown(PART_TEXT, room, PAGE_ELEMENTS));
                alone.push(content::markdown(grey));
                alone
            }
        }
    }

    /// One page of what the fold holds, and the buttons under it.
    fn shown(&self, part: usize, room: usize, most: usize) -> Vec<Value> {
        held_page(
            self.text,
            part,
            room,
            most,
            self.page,
            self.paged,
            self.close.clone(),
        )
    }
}

/// One page of what an open fold holds, and under it the buttons that step
/// through its pages and fold it again. `part` is the most Markdown one
/// element takes, `room` and `most` what a page may weigh and hold.
fn held_page(
    text: &str,
    part: usize,
    room: usize,
    most: usize,
    page: usize,
    paged: &dyn Fn(usize) -> Value,
    close: Value,
) -> Vec<Value> {
    let parts = split_markdown(text, part.max(256))
        .iter()
        .map(|part| content::markdown(part))
        .collect();
    let pages = pages_capped(parts, room, most.max(1));
    let page = page.min(pages.len().saturating_sub(1));
    let mut shown = pages.get(page).cloned().unwrap_or_default();
    let heavy = content::card(shown.clone()).to_string().len() >= FOLD_BUTTON_FROM;
    let mut row = Vec::new();
    if page > 0 {
        row.push(content::callback_button("‹ Previous", paged(page - 1)));
    }
    if page + 1 < pages.len() {
        row.push(content::callback_button("Next ›", paged(page + 1)));
    }
    if pages.len() > 1 {
        shown.push(content::markdown(&format!(
            "<font color='grey'>page {} of {}</font>",
            page + 1,
            pages.len()
        )));
    }
    if pages.len() > 1 || heavy {
        row.push(content::callback_button("Fold", close));
        shown.push(content::button_row(row));
    }
    shown
}

/// A turn's card with every fold closed, without its tail: the whole main
/// view (`whole`) when it fits beside the tail, or else its start and its
/// end with the middle folded, which `view` may have open on one page.
fn base_elements(
    run: &[Entry],
    whole: &[Value],
    tail: &[Value],
    view: TurnView,
    progress: &Progress,
    open: &dyn Fn(usize) -> Option<Value>,
    to: &dyn Fn(TurnView) -> Value,
) -> Vec<Value> {
    let button = |label: &str, view: TurnView| content::callback_button(label, to(view));
    let weight = |elements: &[Value]| content::card(elements.to_vec()).to_string().len();
    let tail_weight = weight(tail);
    if weight(whole) + tail_weight <= TURN_WEIGHT
        && element_count(whole) + element_count(tail) <= CARD_ELEMENTS
    {
        return whole.to_vec();
    }
    // Even its words are too long for one card: its start and its end, as
    // much of each as fits, and between them a fold that opens on the rest
    // one page at a time, as an earlier conversation's card does. Three
    // pages fit in a card: the start, one from the middle, the end.
    let room = TURN_WEIGHT
        .saturating_sub(tail_weight + 3 * 1024)
        .max(6 * 1024);
    let unit = room / 3;
    let unit_elements = CARD_ELEMENTS.saturating_sub(element_count(tail) + 12) / 3;
    let elements = main_elements(run, progress, unit / 2, open);
    let pages = pages_capped(elements, unit, unit_elements.max(1));
    let count = pages.len();
    // The end takes two pages while the middle is folded, when there are
    // pages enough to leave one folded.
    let end = if count >= 4 { count - 2 } else { count - 1 };
    let mut elements = pages[0].clone();
    let fold = |elements: &mut Vec<Value>| {
        elements.push(content::markdown("<font color='grey'>⋯</font>"));
    };
    match view {
        TurnView::MainPage(page) if (1..count - 1).contains(&page) => {
            fold(&mut elements);
            elements.push(content::markdown(&format!(
                "<font color='grey'>page {} of {count}</font>",
                page + 1
            )));
            elements.extend(pages[page].iter().cloned());
            let mut row = Vec::new();
            if page > 1 {
                row.push(button("‹ Previous", TurnView::MainPage(page - 1)));
            }
            if page + 2 < count {
                row.push(button("Next ›", TurnView::MainPage(page + 1)));
            }
            row.push(button("Fold", TurnView::Main));
            elements.push(content::button_row(row));
            fold(&mut elements);
            elements.extend(pages[count - 1].iter().cloned());
        }
        _ => {
            if end > 1 {
                fold(&mut elements);
                let label = if end == 2 {
                    "Page 2".to_owned()
                } else {
                    format!("Pages 2–{end}")
                };
                elements.push(button(&label, TurnView::MainPage(1)));
                fold(&mut elements);
            }
            for page in &pages[end.max(1)..] {
                elements.extend(page.iter().cloned());
            }
        }
    }
    elements
}

/// The main view's elements: words whole, and one line for each run of
/// tools, each call that stands alone and each compaction. `open` gives
/// what a tap on the line that starts at an entry asks for, when something
/// is folded behind it.
fn main_elements(
    run: &[Entry],
    progress: &Progress,
    part: usize,
    open: &dyn Fn(usize) -> Option<Value>,
) -> Vec<Value> {
    let pairs = Pairs::of(run);
    let mut elements = Vec::new();
    let mut index = 0;
    while index < run.len() {
        match &run[index].kind {
            // It shows with its call.
            EntryKind::ToolResult { .. } if pairs.is_paired_result(index) => index += 1,
            EntryKind::Tool { .. } if alone_at(run, &pairs, index) => {
                let (result, next) = result_at(run, &pairs, index);
                // A call paired with its result runs until the result comes,
                // beside the others made with it; otherwise only the last
                // step can be under way.
                let running = progress.running()
                    && if run[index].call.is_some() {
                        result.is_none()
                    } else {
                        next == run.len()
                    };
                let (line, _) = row_markdown(&run[index], result, running);
                // The rest of its output opens from the line.
                elements.push(fold(&line, open(index)));
                index = next;
            }
            EntryKind::Tool { .. } | EntryKind::ToolResult { .. } => {
                let end = tool_run_end(run, &pairs, index);
                let tools = run_entries(run, &pairs, index, end);
                // The turn's last run: only fetches, which run on lines of
                // their own, and results may follow it.
                let last_run = run[end..].iter().all(|entry| {
                    is_fetch(entry) || matches!(entry.kind, EntryKind::ToolResult { .. })
                });
                // A call under way: the run reads as running, behind a dot,
                // and the call shows under it, as the terminal draws it
                // ("⎿ $ cargo test").
                let under_way = match progress {
                    Progress::Running { call } if last_run && !call.ended => {
                        // The terminal keeps a call that has ended as its
                        // step until something follows it; its result is
                        // then the run's last entry.
                        let last = if call.shown {
                            tools
                                .iter()
                                .rev()
                                .find(|entry| matches!(entry.kind, EntryKind::Tool { .. }))
                        } else {
                            tools.last()
                        };
                        match last {
                            Some(Entry {
                                kind: EntryKind::Tool { name },
                                text,
                                ..
                            }) => Some((name.clone(), text.clone())),
                            _ => None,
                        }
                    }
                    _ => None,
                };
                // A run of shell commands reads as what the one under way is
                // doing, and for how long ("Launching app and confirming
                // Mintegral init on the phone · 1m 23s"); beside searches,
                // reads or server calls it is counted in the run's line,
                // unless the line is the screen's own: the terminal draws
                // the step it is on, whatever the run held before it.
                let quiet = tools.iter().all(|e| match &e.kind {
                    EntryKind::Tool { name } => QUIET_TOOLS.contains(&name.as_str()),
                    _ => true,
                });
                let doing = match progress {
                    Progress::Running { call } if under_way.is_some() && (quiet || call.shown) => {
                        call.doing.as_ref().map(|doing| (doing, call.elapsed))
                    }
                    _ => None,
                };
                let doing_shown = doing.is_some();
                let mut title = match doing {
                    Some((doing, elapsed)) => {
                        let mut title =
                            SessionTranscriptScanner::clipped(doing, PREVIEW_LINE as i32);
                        if let Some(elapsed) = elapsed.filter(|e| e.as_secs() >= 2) {
                            title.push_str(&format!(
                                " · {}",
                                SessionTranscriptScanner::duration(elapsed.as_millis() as f64)
                            ));
                        }
                        title
                    }
                    None => TranscriptFold::summary(
                        &tools,
                        SessionTranscriptAgent::ClaudeCode,
                        under_way.is_some(),
                    ),
                };
                // The screen's own line says nothing of failures; the run's
                // line counts them once the terminal folds the step into it.
                let failed = TranscriptFold::failed_count(&tools);
                let screens_line =
                    matches!(progress, Progress::Running { call } if call.shown) && doing_shown;
                if failed > 0 && !screens_line {
                    title.push_str(&format!(" · {failed} failed"));
                }
                let mut line = match &under_way {
                    Some(_) => format!("{} {}", dot("grey"), escape(&title)),
                    None => escape(&title),
                };
                // The call stays with its line, so what a tap opens comes
                // under both.
                if let Some((name, input)) = under_way {
                    let input = SessionTranscriptScanner::one_line(title_input(&name, &input));
                    let call = if name == "Bash" {
                        format!("$ {input}")
                    } else {
                        format!("{name}  {input}")
                    };
                    line.push_str(&format!(
                        "\n<font color='grey'>⎿ {}</font>",
                        escape(&SessionTranscriptScanner::clipped(&call, HINT_LINE as i32))
                    ));
                }
                elements.push(fold(&line, open(index)));
                index = end;
            }
            EntryKind::Compacted { automatic } => {
                elements.push(fold(compacted_title(*automatic), open(index)));
                index += 1;
            }
            _ => {
                elements.extend(words(&run[index], part));
                index += 1;
            }
        }
    }
    elements
}

// ---- An earlier conversation, in one card ---------------------------------

/// How much one page of an earlier conversation weighs, as card JSON. A
/// card shows three (the first exchange, one picked, the last).
const PAGE_WEIGHT: usize = 7 * 1024;
/// How much Markdown goes into one element of such a page.
const PAGE_TEXT: usize = 5 * 1024;

/// How many elements one page of such a card holds: three pages and what
/// frames them stay under Feishu's 200.
const HISTORY_PAGE_ELEMENTS: usize = 60;

/// What an earlier conversation's card may weigh, as JSON: Feishu takes
/// 30 KB.
const HISTORY_WEIGHT: usize = 28 * 1024;

/// One exchange of an earlier conversation, as pages: the message and all
/// that came back, in order, each run of tools folded to a line, as a
/// turn's card shows them. What each fold holds (`held`, by the entry of
/// the exchange's run its line starts at) is in no page: a tap on the
/// fold's line opens it under the line.
#[derive(Debug, Clone, PartialEq)]
pub struct Exchange {
    pub pages: Vec<Vec<Value>>,
    pub held: BTreeMap<usize, String>,
}

/// Where a history card stands: the exchange picked, and its page.
pub type Spot = (usize, HistoryPage);

/// An earlier conversation cut into exchanges, each starting at a message.
/// Their folds ask the topic `root` for what they hold.
pub fn exchanges(root: &str, entries: &[Entry]) -> Vec<Exchange> {
    let mut starts: Vec<usize> = entries
        .iter()
        .enumerate()
        .filter(|(_, e)| e.kind == EntryKind::User)
        .map(|(i, _)| i)
        .collect();
    if starts.first() != Some(&0) && !entries.is_empty() {
        starts.insert(0, 0);
    }
    starts
        .iter()
        .enumerate()
        .map(|(n, &start)| {
            let end = starts.get(n + 1).copied().unwrap_or(entries.len());
            exchange(root, n, &entries[start..end])
        })
        .collect()
}

fn exchange(root: &str, number: usize, entries: &[Entry]) -> Exchange {
    let (message, run) = match entries.split_first() {
        Some((first, rest)) if first.kind == EntryKind::User => (Some(first), rest),
        _ => (None, entries),
    };
    let mut elements: Vec<Value> = message
        .map(|m| {
            split_markdown(&quoted(&m.text), PAGE_TEXT)
                .iter()
                .map(|p| content::markdown(p))
                .collect()
        })
        .unwrap_or_default();
    let folds = folds(run);
    // What the card shows around the fold is not known here: the card puts
    // it on the line (`back`) when it is drawn.
    let open = |index: usize| {
        folds.contains_key(&index).then(|| {
            let spot: Spot = (
                number,
                HistoryPage::Open {
                    open: index,
                    page: 0,
                    back: None,
                },
            );
            serde_json::json!({ "topic": root, "history": spot })
        })
    };
    elements.extend(main_elements(run, &Progress::Ended, PAGE_TEXT, &open));
    let mut pages = pages_capped(elements, PAGE_WEIGHT, HISTORY_PAGE_ELEMENTS);
    if pages.is_empty() {
        pages.push(Vec::new());
    }
    let pairs = Pairs::of(run);
    let held = folds
        .iter()
        .map(|(&start, &end)| (start, held(run, &pairs, start, end)))
        .collect();
    Exchange { pages, held }
}

/// Elements into pages of at most `limit` bytes of JSON and `most`
/// elements, as Feishu counts them.
fn pages_capped(elements: Vec<Value>, limit: usize, most: usize) -> Vec<Vec<Value>> {
    let mut pages = Vec::new();
    let mut page: Vec<Value> = Vec::new();
    let mut weight = 0;
    let mut count = 0;
    for element in elements {
        let size = element.to_string().len();
        let parts = element_count(std::slice::from_ref(&element));
        if (weight + size > limit || count + parts > most) && !page.is_empty() {
            pages.push(std::mem::take(&mut page));
            weight = 0;
            count = 0;
        }
        weight += size;
        count += parts;
        page.push(element);
    }
    if !page.is_empty() {
        pages.push(page);
    }
    pages
}

/// An earlier conversation in one card: its first exchange and its last,
/// and between them a fold that opens on one exchange at a time, with
/// buttons to step through them and through an exchange's own pages. A tap
/// on a run of tools opens that run, and only that one, under its line, a
/// page at a time; a tap on the open line folds it again, and the card is
/// as it was.
pub fn history_card(root: &str, exchanges: &[Exchange], spot: Option<Spot>) -> Value {
    let count = exchanges.len();
    // The card under an open fold, and the fold.
    let (base, fold) = match spot {
        Some((e, HistoryPage::Open { open, page, back })) => (
            back.map(|(e, page)| (e, HistoryPage::Words(page))),
            Some((e, open, page)),
        ),
        // A card from before a tap opened one fold: the exchange it showed.
        Some((e, HistoryPage::Output { .. })) => (
            (e > 0 && e + 1 < count).then_some((e, HistoryPage::Words(0))),
            None,
        ),
        spot => (spot, None),
    };
    let back = match base {
        Some((e, HistoryPage::Words(page))) => Some((e, page)),
        _ => None,
    };
    let at = |spot: Option<Spot>| serde_json::json!({ "topic": root, "history": spot });
    let mut elements = history_elements(root, exchanges, base);
    // Each line that opens says what to come back to when it is folded.
    for element in &mut elements {
        if let Some(page) = element.pointer_mut("/behaviors/0/value/history/1")
            && page["open"].is_u64()
        {
            page["back"] = serde_json::json!(back);
        }
    }
    let text = fold.and_then(|(e, open, _)| exchanges.get(e)?.held.get(&open));
    if let (Some((e, open, page)), Some(text)) = (fold, text) {
        let fold = OpenFold {
            asks: &|value| value["history"][0] == e && value["history"][1]["open"] == open,
            text,
            page,
            paged: &|page| at(Some((e, HistoryPage::Open { open, page, back }))),
            close: at(base),
            yields: false,
        };
        let whole = elements.clone();
        elements = fold.open_in(elements, &whole, HISTORY_WEIGHT, &[]);
    }
    content::card(elements)
}

/// An earlier conversation's card with every fold closed: its first
/// exchange, the exchange and page `spot` picks between two "⋯" marks (or
/// the button that opens them), and its last exchange.
fn history_elements(root: &str, exchanges: &[Exchange], spot: Option<Spot>) -> Vec<Value> {
    let button = |label: &str, to: Option<Spot>| {
        content::callback_button(label, serde_json::json!({ "topic": root, "history": to }))
    };
    let count = exchanges.len();
    let mut elements = Vec::new();
    let Some(first) = exchanges.first() else {
        return elements;
    };
    elements.extend(first.pages[0].iter().cloned());
    // Pages the first and last views leave out, if any.
    let more_pages = exchanges.iter().position(|x| x.pages.len() > 1);
    let opening = match (count, more_pages) {
        (3, _) => Some(("Exchange 2".to_owned(), (1, HistoryPage::Words(0)))),
        (4.., _) => Some((
            format!("Exchanges 2–{}", count - 1),
            (1, HistoryPage::Words(0)),
        )),
        (_, Some(e)) => Some(("More".to_owned(), (e, HistoryPage::Words(1)))),
        _ => None,
    };
    let grey = |text: &str| content::markdown(&format!("<font color='grey'>{text}</font>"));
    let spot = spot.and_then(|(e, page)| match page {
        HistoryPage::Words(p) if exchanges.get(e).is_some_and(|x| p < x.pages.len()) => {
            Some((e, p))
        }
        _ => None,
    });
    if opening.is_some() {
        elements.push(grey("⋯"));
        match spot {
            None => {
                if let Some((label, open)) = opening {
                    elements.push(button(&label, Some(open)));
                }
            }
            Some((e, p)) => {
                let pages = exchanges[e].pages.len();
                let place = if pages > 1 {
                    format!("{} of {count} · page {} of {pages}", e + 1, p + 1)
                } else {
                    format!("{} of {count}", e + 1)
                };
                elements.push(grey(&place));
                elements.extend(exchanges[e].pages[p].iter().cloned());
                let words = HistoryPage::Words;
                let mut row = Vec::new();
                if e > 0 {
                    row.push(button("‹ Previous", Some((e - 1, words(0)))));
                }
                if e + 1 < count {
                    row.push(button("Next ›", Some((e + 1, words(0)))));
                }
                if p + 1 < pages {
                    row.push(button("Next page", Some((e, words(p + 1)))));
                }
                // The answer usually closes the exchange.
                if p + 2 < pages {
                    row.push(button("Last page", Some((e, words(pages - 1)))));
                }
                row.push(button("Fold", None));
                elements.push(content::button_row(row));
            }
        }
        elements.push(grey("⋯"));
    }
    if count > 1 {
        elements.extend(exchanges[count - 1].pages[0].iter().cloned());
    }
    elements
}

/// The line Claude Code ends a turn with: "✻ Cogitated for 1m 2s · done
/// 6:05 PM", on this host's clock, as at the desk. A message stays as it
/// was posted, so the clock reads as it did then.
fn turn_line(text: &str, at: Option<SystemTime>) -> String {
    match at {
        Some(at) => format!(
            "✻ {text} · done {}",
            done_time(DateTime::<Local>::from(at), Local::now())
        ),
        None => format!("✻ {text}"),
    }
}

/// When a turn ended, as Claude Code writes it after "done": the time on
/// the same day, the weekday and time within the week, the date before
/// that (its default `en-US` hour and minute).
fn done_time<Tz: TimeZone>(at: DateTime<Tz>, now: DateTime<Tz>) -> String
where
    Tz::Offset: std::fmt::Display,
{
    let days = (now.date_naive() - at.date_naive()).num_days();
    let format = match days {
        0 => "%-I:%M %p",
        1..=6 => "%A %-I:%M %p",
        _ => "%A, %b %-d, %-I:%M %p",
    };
    at.format(format).to_string()
}

/// A message the person typed somewhere else (at the desk, on the phone),
/// set off as the terminal sets off what was typed, with nothing added.
pub fn desk_message(text: &str) -> String {
    quoted(text)
}

/// A note as the terminal prints it: dim, after the mark it sets before
/// it ("⎿ Read docs/plan.md (3 lines)", "● Task … completed"), its further
/// lines under the text.
fn marked(mark: Option<&str>, text: &str) -> String {
    text.lines()
        .enumerate()
        .map(|(n, line)| {
            let lead = match mark {
                Some(mark) if n == 0 => format!("{mark} "),
                Some(_) => "\u{3000}".to_owned(),
                None => String::new(),
            };
            format!("<font color='grey'>{lead}{}</font>", escape(line))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn quoted(text: &str) -> String {
    text.lines()
        .map(|line| format!("> {line}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Markdown's own characters in a line meant as plain text.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(
            c,
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '#' | '~' | '|'
        ) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// `text` as a code block, with a fence longer than any run of backticks in it.
pub fn fenced(text: &str) -> String {
    let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(longest.max(2) + 1);
    format!("{fence}\n{text}\n{fence}")
}

/// Cuts Markdown into parts of at most about `limit` bytes, between
/// paragraphs and never inside a code block. A single paragraph longer than
/// the limit is cut between lines; a block's fence is closed and opened
/// again around the cut. A single line longer than the limit is cut too.
pub fn split_markdown(text: &str, limit: usize) -> Vec<String> {
    if text.len() <= limit {
        return vec![text.to_string()];
    }
    let mut parts = Vec::new();
    let mut part = String::new();
    let mut fence: Option<String> = None;
    for line in text
        .split_inclusive('\n')
        .flat_map(|line| cut_line(line, limit))
    {
        let trimmed = line.trim_start();
        let marker: String = trimmed
            .chars()
            .take_while(|&c| c == '`' || c == '~')
            .collect();
        let toggles = marker.len() >= 3
            && match &fence {
                None => true,
                Some(open) => marker.starts_with(open.as_str()) && trimmed.trim_end() == marker,
            };
        if part.len() + line.len() > limit && !part.is_empty() {
            match &fence {
                Some(open) => {
                    if !part.ends_with('\n') {
                        part.push('\n');
                    }
                    part.push_str(&format!("{open}\n"));
                    parts.push(std::mem::take(&mut part));
                    // The fence again, so the rest stays code.
                    part.push_str(&format!("{open}\n"));
                }
                None => parts.push(std::mem::take(&mut part)),
            }
        }
        part.push_str(line);
        if toggles {
            fence = match fence {
                None => Some(marker),
                Some(_) => None,
            };
        }
    }
    if !part.is_empty() {
        parts.push(part);
    }
    parts
}

/// A line in pieces of at most `limit` bytes, cut between characters.
fn cut_line(line: &str, limit: usize) -> Vec<&str> {
    let mut pieces = Vec::new();
    let mut rest = line;
    while rest.len() > limit {
        let mut at = limit;
        while !rest.is_char_boundary(at) {
            at -= 1;
        }
        pieces.push(&rest[..at]);
        rest = &rest[at..];
    }
    pieces.push(rest);
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;
    use muxview_core::{ClaudeScreensBackgroundAgent, ClaudeScreensBackgroundWorkflow};
    use serde_json::json;

    fn entry(kind: EntryKind, text: &str) -> Entry {
        Entry::new(kind, text.to_string())
    }

    fn tool(name: &str, input: &str) -> Entry {
        entry(EntryKind::Tool { name: name.into() }, input)
    }

    fn running() -> Progress {
        Progress::Running {
            call: Underway::default(),
        }
    }

    fn ok(text: &str) -> Entry {
        entry(EntryKind::ToolResult { failed: false }, text)
    }

    /// The Markdown of a card's elements, in order: a line that opens reads
    /// as its words, without the mark that says it opens.
    fn texts(card: &Value) -> Vec<String> {
        card["body"]["elements"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|e| {
                e["content"]
                    .as_str()
                    .or_else(|| e["elements"][0]["content"].as_str())
                    .map(|text| text.replace(OPENS, ""))
            })
            .collect()
    }

    /// What a tap on each line that opens asks for, in order.
    fn taps(elements: &[Value]) -> Vec<Value> {
        elements
            .iter()
            .filter(|e| e["tag"] == "interactive_container")
            .map(|e| e["behaviors"][0]["value"].clone())
            .collect()
    }

    /// What the button labelled `label` asks for, wherever it sits.
    fn button(card: &Value, label: &str) -> Option<Value> {
        fn find(value: &Value, label: &str) -> Option<Value> {
            match value {
                Value::Object(map) => {
                    if map.get("tag") == Some(&json!("button")) && map["text"]["content"] == label {
                        return Some(map["behaviors"][0]["value"].clone());
                    }
                    map.values().find_map(|v| find(v, label))
                }
                Value::Array(list) => list.iter().find_map(|v| find(v, label)),
                _ => None,
            }
        }
        find(card, label)
    }

    /// The view a tap or a button on a turn's card asks for.
    fn view_of(tap: &Value) -> TurnView {
        serde_json::from_value(tap["view"].clone()).unwrap()
    }

    /// Every page of the fold a tap opens in an ended turn's card, each as
    /// the card that shows it, stepped through with "Next ›". Each fits a
    /// message.
    fn opened_pages(run: &[Entry], tap: &Value) -> Vec<Value> {
        let mut cards = Vec::new();
        let mut view = Some(view_of(tap));
        while let Some(at) = view {
            let card = turn_card("r", 7, run, Vec::new(), at, &Progress::Ended);
            assert!(
                card.to_string().len() <= 30 * 1024,
                "{at:?}: {} bytes",
                card.to_string().len()
            );
            let count = element_count(card["body"]["elements"].as_array().unwrap());
            assert!(count <= 200, "{at:?}: {count} elements");
            view = button(&card, "Next ›").map(|next| view_of(&next));
            cards.push(card);
            assert!(cards.len() < 500, "the pages end");
        }
        cards
    }

    const REVIEWED: &str = "Advisor has reviewed the conversation and will apply the feedback";

    /// Claude Code draws an advisor call on a line of its own, "● Advising
    /// using Fable 5.2", between the runs of tools it splits.
    #[test]
    fn an_advisor_call_stands_on_its_own_line() {
        let run = vec![
            tool("Grep", "TODO"),
            ok("a.rs:1"),
            tool("advisor", "Fable 5.2"),
            ok(REVIEWED),
            tool("Bash", "cargo test"),
            ok("ok"),
        ];
        let card = turn_card(
            "om_root",
            1,
            &run,
            Vec::new(),
            TurnView::Main,
            &Progress::Ended,
        );
        let texts = texts(&card);
        assert_eq!(texts[0], "Searched for 1 pattern");
        assert_eq!(
            texts[1],
            format!(
                "<font color='green'>●</font> **Advising** <font color='grey'>using Fable 5.2</font>\n\
                 <font color='grey'>⎿ ✓ {REVIEWED}</font>"
            )
        );
        assert_eq!(texts[2], "Ran 1 shell command");
        assert!(!card.to_string().contains("called 1 tool"));
        // Its words are in the post too, and it is no fold: its line shows
        // all there is, and only the two runs open.
        assert!(turn_markdown(&run).contains("**Advising** <font color='grey'>using Fable 5.2"));
        assert_eq!(
            folds(&run).keys().copied().collect::<Vec<_>>(),
            [0, 4],
            "the runs before and after it"
        );
        assert_eq!(taps(card["body"]["elements"].as_array().unwrap()).len(), 2);

        let failed = [
            tool("advisor", ""),
            entry(
                EntryKind::ToolResult { failed: true },
                "Advisor unavailable (overloaded)",
            ),
        ];
        assert_eq!(
            row_markdown(&failed[0], Some(&failed[1]), false).0,
            "<font color='red'>●</font> **Advising**\n\
             <font color='red'>⎿ Advisor unavailable (overloaded)</font>"
        );
    }

    /// The step under way wears a dot, and a run of tools reads as running,
    /// with "…"; once the turn is over, nothing does.
    #[test]
    fn the_step_under_way_wears_a_dot() {
        let advising = vec![
            entry(EntryKind::Assistant, "Asking."),
            tool("advisor", "Fable 5.2"),
        ];
        let line = |progress: Progress| {
            texts(&turn_card(
                "r",
                1,
                &advising,
                Vec::new(),
                TurnView::Main,
                &progress,
            ))[1]
                .clone()
        };
        assert!(line(running()).starts_with("<font color='grey'>●</font> **Advising**"));
        assert!(line(Progress::Ended).starts_with("<font color='grey'>●</font> **Advising**"));

        let calls = vec![
            tool("Read", "src/a.rs"),
            ok("fn a() {}"),
            tool("Bash", "cargo test"),
        ];
        let card =
            |progress: Progress| turn_card("r", 1, &calls, Vec::new(), TurnView::Main, &progress);
        let lit = card(running());
        assert_eq!(
            texts(&lit),
            [
                "<font color='grey'>●</font> Reading 1 file, running 1 shell command…\n\
              <font color='grey'>⎿ $ cargo test</font>"
            ]
        );
        // The run opens on its calls while it runs too.
        assert_eq!(lit["body"]["elements"][0]["tag"], "interactive_container");
        let ended = card(Progress::Ended);
        assert_eq!(texts(&ended), ["Read 1 file, ran 1 shell command"]);
        assert_eq!(taps(ended["body"]["elements"].as_array().unwrap()).len(), 1);
    }

    /// Calls Claude Code doesn't fold stand on lines of their own, as its
    /// screen draws them, between the runs they split; a tap on a line
    /// opens the whole of what it was given and what came of it.
    #[test]
    fn calls_claude_code_does_not_fold_stand_on_their_own_lines() {
        let run = vec![
            tool("Skill", "android-ad-device-testing"),
            ok("Launching skill: android-ad-device-testing"),
            tool("Yield", ""),
            ok("The wait has ended. The line after this result says why."),
            tool("Bash", "./gradlew test"),
            ok("BUILD SUCCESSFUL"),
            tool("WebFetch", "https://example.com/notes"),
            ok("Release notes\nFixed the crash\nFaster start"),
        ];
        let card = turn_card("r", 1, &run, Vec::new(), TurnView::Main, &Progress::Ended);
        assert_eq!(
            texts(&card)[..4],
            [
                "<font color='green'>●</font> **Skill**(android-ad-device-testing)\n\
                 <font color='grey'>⎿ Loaded skill</font>"
                    .to_owned(),
                "<font color='green'>●</font> **Waited for background work**".to_owned(),
                "Ran 1 shell command".to_owned(),
                "<font color='green'>●</font> **WebFetch**(https://example.com/notes)\n\
                 <font color='grey'>⎿ Release notes</font>\n\
                 <font color='grey'>… +2 lines</font>"
                    .to_owned(),
            ]
        );
        // The rest is not in the card: each line opens on it.
        assert!(!card.to_string().contains("Faster start"));
        let elements = card["body"]["elements"].as_array().unwrap();
        assert_eq!(taps(elements).len(), 4);
        let opened = opened_pages(&run, &taps(elements)[3]);
        assert!(opened[0].to_string().contains("Faster start"));
        assert!(turn_markdown(&run).contains("Faster start"));

        // A wait under way says so.
        let waiting = [tool("Yield", "")];
        let card = turn_card("r", 1, &waiting, Vec::new(), TurnView::Main, &running());
        assert_eq!(
            texts(&card),
            ["<font color='grey'>●</font> **Waiting for background work…**"]
        );
    }

    /// A call with its id in the log.
    fn call(name: &str, input: &str, id: &str) -> Entry {
        Entry {
            call: Some(id.into()),
            ..tool(name, input)
        }
    }

    /// What came of the call `id`.
    fn came(id: &str, text: &str) -> Entry {
        Entry {
            call: Some(id.into()),
            ..ok(text)
        }
    }

    const FETCH: &str = "https://example.com/guide/headings\nRead the heading guide\n\n\
                         Prompt:\nRead https://example.com/guide/headings and list its rules.";

    /// A call to Claude Code's web-fetch agent stands on a line of its own,
    /// even made together with other calls, as the terminal draws it: its
    /// address, and what came back. The calls made with it fold into their
    /// own line. The log pairs each result with its call by id, wherever it
    /// writes it, so each line opens on its own calls with what came of them.
    #[test]
    fn a_fetch_stands_alone_beside_the_calls_made_with_it() {
        let run = vec![
            call("Fetch", FETCH, "f"),
            call("Bash", "ls guide", "b1"),
            came("b1", "headings.md\nlists.md"),
            call("Bash", "wc -l guide/*.md", "b2"),
            came(
                "f",
                "Received 27 bytes\n\nDone (2 tool uses · 13k tokens · 8s)\n\n\
                 Headings use sentence case.",
            ),
            came("b2", "12 total"),
            entry(EntryKind::Assistant, "Sentence case."),
        ];
        let card = turn_card("r", 1, &run, Vec::new(), TurnView::Main, &Progress::Ended);
        assert_eq!(
            texts(&card),
            [
                "<font color='green'>●</font> **Fetch**(https://example.com/guide/headings)\n\
                 <font color='grey'>⎿ Received 27 bytes</font>",
                "Ran 2 shell commands",
                "Sentence case.",
            ]
        );
        let elements = card["body"]["elements"].as_array().unwrap();
        let taps = taps(elements);
        assert_eq!(taps.len(), 2);
        let fetched = opened_pages(&run, &taps[0])[0].to_string();
        assert!(
            fetched.contains("Headings use sentence case.")
                && fetched.contains("Prompt:")
                && !fetched.contains("12 total"),
            "{fetched}"
        );
        let ran = opened_pages(&run, &taps[1])[0].to_string();
        assert!(
            ran.contains("12 total") && !ran.contains("Headings use sentence case."),
            "{ran}"
        );
        // Each command shows with its own output, though the log has the
        // fetch's between them.
        let pairs = Pairs::of(&run);
        let held = held(&run, &pairs, 1, folds(&run)[&1]);
        let at = |text: &str| held.find(text).unwrap();
        assert!(at("ls guide") < at("headings.md") && at("lists.md") < at("wc -l"));
        assert!(at("wc -l") < at("12 total") && !held.contains("Received"));
        let markdown = turn_markdown(&run);
        assert!(
            markdown.contains("**Fetch**(https://example.com/guide/headings)")
                && markdown.contains("Headings use sentence case.")
                && markdown.contains("*Ran 2 shell commands*"),
            "{markdown}"
        );
    }

    /// While they run, the fetch says so on its line and the command made
    /// with it reads as what the screen says it is doing, whichever was
    /// made first; each says it is done as it ends.
    #[test]
    fn a_fetch_runs_beside_the_calls_made_with_it() {
        let fetching = "<font color='grey'>●</font> **Fetch**(https://example.com/guide/headings)\n\
                        <font color='grey'>⎿ Fetching…</font>";
        let listing = "<font color='grey'>●</font> Listing the guide's pages\n\
                       <font color='grey'>⎿ $ ls guide</font>";
        let shown = Progress::Running {
            call: Underway {
                doing: Some("Listing the guide's pages".into()),
                shown: true,
                ..Default::default()
            },
        };
        let card = |run: &[Entry], progress: &Progress| {
            texts(&turn_card(
                "r",
                1,
                run,
                Vec::new(),
                TurnView::Main,
                progress,
            ))
        };
        let run = vec![call("Fetch", FETCH, "f"), call("Bash", "ls guide", "b1")];
        assert_eq!(card(&run, &shown), [fetching, listing]);
        let reversed = vec![call("Bash", "ls guide", "b1"), call("Fetch", FETCH, "f")];
        assert_eq!(card(&reversed, &shown), [listing, fetching]);

        // The command ends first; the fetch runs on.
        let mut listed = run.clone();
        listed.push(came("b1", "headings.md"));
        assert_eq!(card(&listed, &running()), [fetching, "Ran 1 shell command"]);
        // The fetch ends first; the command runs on.
        let mut fetched = run.clone();
        fetched.push(came(
            "f",
            "Received 27 bytes\n\nHeadings use sentence case.",
        ));
        assert_eq!(
            card(&fetched, &shown),
            [
                "<font color='green'>●</font> **Fetch**(https://example.com/guide/headings)\n\
                 <font color='grey'>⎿ Received 27 bytes</font>",
                listing,
            ]
        );
    }

    /// A step on the screen that is a fetch is found in the log by its
    /// address; the log's last call is the last that is no fetch.
    #[test]
    fn a_fetch_on_the_screen_is_found_in_the_log_by_its_address() {
        let run = vec![call("Fetch", FETCH, "f"), call("Bash", "ls guide", "b1")];
        let fetching = step(
            "Fetch(https://example.com/guide/headings)",
            &["⎿ Fetching…"],
        );
        assert!(is_fetch_step(&fetching) && is_logged_fetch(&run, &fetching));
        // Another page on the same site is another fetch, not logged yet.
        let other = step(
            "Fetch(https://example.com/guide/headings/levels)",
            &["⎿ Initializing…"],
        );
        assert!(is_fetch_step(&other) && !is_logged_fetch(&run, &other));
        let listing = step("Listing the guide's pages", &["⎿ $ ls guide"]);
        assert!(!is_fetch_step(&listing) && !is_logged_fetch(&run, &listing));
        let doing = Some("Listing the guide's pages");
        assert!(is_last_call(&run, doing, &listing));
        let reversed = vec![run[1].clone(), run[0].clone()];
        assert!(is_last_call(&reversed, doing, &listing));
        assert!(!is_last_call(&reversed, None, &fetching));
    }

    /// Calls made together, with their ids, each show as Claude Code draws
    /// them: a wait for background work on its line, an edit in its run.
    #[test]
    fn calls_made_together_pair_by_their_ids() {
        let run = vec![
            call("Write", "notes.md", "w"),
            call("Yield", "", "y"),
            came("w", "Wrote 3 lines to notes.md"),
            came("y", "The wait has ended."),
        ];
        let card = turn_card("r", 1, &run, Vec::new(), TurnView::Main, &Progress::Ended);
        assert_eq!(
            texts(&card),
            [
                "Edited 1 file +3",
                "<font color='green'>●</font> **Waited for background work**",
            ]
        );
    }

    /// Calls made together, read without their ids, stay folded: their
    /// results may come in any order, and none may show under the wrong call.
    #[test]
    fn a_batch_of_calls_stays_folded() {
        let run = vec![
            tool("Write", "notes.md"),
            tool("Yield", ""),
            ok("Wrote 3 lines to notes.md"),
            ok("The wait has ended."),
        ];
        let card = turn_card("r", 1, &run, Vec::new(), TurnView::Main, &Progress::Ended);
        let texts = texts(&card);
        assert_eq!(texts.len(), 1, "{texts:?}");
        assert!(!card.to_string().contains("Waited for background work"));
    }

    /// A turn too long for one card shows its start and its end, as much of
    /// each as fits, with a fold between them that opens on the middle one
    /// page at a time; the working line stays at the foot.
    #[test]
    fn a_turn_too_long_for_a_card_folds_its_middle() {
        let mut run = Vec::new();
        for n in 0..150 {
            run.push(entry(EntryKind::Assistant, &format!("Step {n}.")));
            run.push(tool("Bash", &format!("check {n}")));
            run.push(ok("ok"));
        }
        let tail = working_tail(&["✽ Kneading… (19m 44s · ↓ 55.3k tokens)".to_owned()]);
        let card = |view| turn_card("r", 1, &run, tail.clone(), view, &Progress::Ended);
        let folded = card(TurnView::Main);
        let words = texts(&folded);
        assert_eq!(words[0], "Step 0.");
        assert!(words.contains(&"Step 149.".to_owned()));
        let fold = words.iter().position(|w| w.contains('⋯')).expect("a fold");
        assert!(fold > 0 && fold < words.iter().position(|w| w == "Step 149.").unwrap());
        let elements = folded["body"]["elements"].as_array().unwrap();
        let opens = elements
            .iter()
            .find(|e| {
                e["tag"] == "button" && e["text"]["content"].as_str().unwrap().starts_with("Page")
            })
            .expect("a button that opens the middle");
        assert_eq!(
            opens["behaviors"][0]["value"]["view"],
            json!({ "MainPage": 1 })
        );
        assert_eq!(
            elements.last().unwrap()["tag"],
            "column_set",
            "the working line last"
        );
        assert!(!folded.to_string().contains("page 2 of"));

        let opened = card(TurnView::MainPage(1));
        let words = texts(&opened);
        assert_eq!(words[0], "Step 0.");
        assert!(
            words
                .iter()
                .any(|w| w.starts_with("<font color='grey'>page 2 of"))
        );
        assert!(words.contains(&"Step 149.".to_owned()));
        assert!(opened.to_string().contains("\"Fold\""));
        for card in [&folded, &opened] {
            assert!(element_count(card["body"]["elements"].as_array().unwrap()) <= 200);
            assert!(card.to_string().len() <= 30 * 1024);
        }

        // A fold tapped on a page of the middle opens, and folding it again
        // shows that page as it was, not the turn folded.
        for (base, card) in [(TurnView::Main, &folded), (TurnView::MainPage(1), &opened)] {
            let lines = taps(card["body"]["elements"].as_array().unwrap());
            assert!(!lines.is_empty());
            for line in [&lines[0], &lines[lines.len() / 2], &lines[lines.len() - 1]] {
                let view = view_of(line);
                let TurnView::Open { at, back, .. } = view else {
                    panic!("a line opens its fold: {view:?}");
                };
                assert_eq!(back.map_or(TurnView::Main, TurnView::MainPage), base);
                let open = turn_card("r", 1, &run, tail.clone(), view, &Progress::Ended);
                let text = open.to_string();
                assert!(
                    text.contains(&format!("Bash  check {}", at / 3)),
                    "{view:?}"
                );
                assert_eq!(text.matches("**Bash  check").count(), 1, "only that one");
                assert!(element_count(open["body"]["elements"].as_array().unwrap()) <= 200);
                assert!(text.len() <= 30 * 1024);
                assert!(text.contains("Kneading…"), "the working line stays");
                let close = taps(open["body"]["elements"].as_array().unwrap())
                    .into_iter()
                    .find(|tap| !matches!(view_of(tap), TurnView::Open { .. }))
                    .expect("the open line folds");
                assert_eq!(view_of(&close), base);
                assert_eq!(
                    &turn_card(
                        "r",
                        1,
                        &run,
                        tail.clone(),
                        view_of(&close),
                        &Progress::Ended
                    ),
                    card
                );
            }
        }
    }

    fn step(title: &str, under: &[&str]) -> ClaudeScreensStep {
        ClaudeScreensStep {
            title: title.into(),
            under: under.iter().map(|line| line.to_string()).collect(),
        }
    }

    /// The step the screen shows stands at the card's foot as the terminal
    /// words it, behind the dot of a step that runs.
    #[test]
    fn the_screens_step_shows_as_the_terminal_words_it() {
        let tail = step_tail(&step(
            "Downloading four screenshots · 6s",
            &["⎿ $ curl -sO https://example.com/a.png (7s)"],
        ));
        let card = serde_json::to_string(&tail).unwrap();
        assert!(
            card.contains("<font color='grey'>●</font> Downloading four screenshots · 6s")
                && card.contains(
                    "<font color='grey'>⎿ $ curl -sO https://example.com/a.png (7s)</font>"
                ),
            "{card}"
        );
    }

    /// Claude Code writes a call to its log when the call ends. A log that
    /// ends in words holds no part of the step on the screen; one that ends
    /// in a call holds the step only when the step is that call.
    #[test]
    fn a_step_is_the_logs_last_call_only_when_it_shows_that_call() {
        let download = step(
            "Downloading four screenshots · 6s",
            &["⎿ $ curl -sO https://example.com/a.png (7s)"],
        );
        let words = vec![entry(EntryKind::Assistant, "Fetching them now.")];
        assert!(!is_last_call(&words, None, &download));
        assert!(!is_last_call(&[], None, &download));

        // The call before it ended; the step is the next one.
        let listed = vec![
            tool("Bash", "ls shots"),
            entry(EntryKind::ToolResult { failed: false }, "a.png"),
        ];
        assert!(!is_last_call(&listed, Some("Listing the shots"), &download));
        // With no output, a finished call leaves no result in the log.
        assert!(!is_last_call(
            &listed[..1],
            Some("Listing the shots"),
            &download
        ));
        // The same call: what it is doing, whatever time the screen adds.
        let same = vec![tool("Bash", "curl -sO https://example.com/a.png")];
        assert!(is_last_call(
            &same,
            Some("Downloading four screenshots"),
            &download
        ));
        // No description: what the call was given, as the screen cuts it.
        let read = step(
            "Reading /tmp/shots/long-press-menu.png",
            &["⎿ /tmp/shots/long-press-menu.png"],
        );
        let logged = vec![
            tool("Read", "/tmp/shots/long-press-menu.png"),
            entry(
                EntryKind::ToolResult { failed: false },
                "Read image (1.2MB)",
            ),
        ];
        assert!(is_last_call(&logged, None, &read));
        assert!(!is_last_call(&logged, None, &download));
        // A call that only starts like the log's last one is a later one,
        // still running; commands often start with a `cd` into the same
        // folder.
        let grepped = vec![
            tool(
                "Bash",
                "cd /home/sam/projects/lighthouse-site/web && grep -rn steps src | head -30",
            ),
            entry(
                EntryKind::ToolResult { failed: false },
                "src/a.tsx:3: steps",
            ),
        ];
        let reading = step(
            "Reading the page's working line",
            &["⎿ $ cd /home/sam/projects/lighthouse-site/web && sed -n 540,640p src/composer.tsx"],
        );
        assert!(!is_last_call(&grepped, None, &reading));
        let cut = step(
            "Finding where the page draws the steps",
            &["⎿ $ cd /home/sam/projects/lighthouse-site/web && grep -rn st…"],
        );
        assert!(is_last_call(&grepped, None, &cut));
        // A thought after the call is printed after it, as words are:
        // whatever step the screen shows under it came later.
        let mut then_thought = logged.clone();
        then_thought.push(entry(EntryKind::Thinking, "Which one next?"));
        assert!(!is_last_call(&then_thought, None, &read));
        let mut then_words = logged.clone();
        then_words.push(entry(EntryKind::Assistant, "Now the next one."));
        assert!(!is_last_call(&then_words, None, &read));
    }

    /// The log's last call has ended and the screen shows another under
    /// way: the run reads as done, with no dot and no call under it.
    #[test]
    fn a_run_reads_as_done_while_another_step_is_under_way() {
        let run = vec![
            entry(EntryKind::Assistant, "Listing first."),
            tool("Bash", "mkdir -p shots"),
        ];
        let card = |ended: bool| {
            let progress = Progress::Running {
                call: Underway {
                    doing: Some("Making the folder".into()),
                    elapsed: Some(Duration::from_secs(90)),
                    ended,
                    shown: false,
                },
            };
            turn_card("r", 1, &run, Vec::new(), TurnView::Main, &progress).to_string()
        };
        assert!(card(false).contains("Making the folder · 1m 30s"));
        let done = card(true);
        assert!(
            done.contains("Ran 1 shell command")
                && !done.contains("Making the folder")
                && !done.contains("⎿ $ mkdir"),
            "{done}"
        );
    }

    /// The terminal keeps a call that has ended as its step, behind its grey
    /// dot with the call under it, until something follows it. The card
    /// keeps it too, in the screen's words, whatever the run held before it.
    #[test]
    fn a_call_that_ended_stays_the_step_while_the_screen_shows_it() {
        let run = vec![
            entry(EntryKind::Assistant, "Listing first."),
            tool("Read", "notes.md"),
            ok("# Notes"),
            tool("Bash", "mkdir -p shots"),
            entry(EntryKind::ToolResult { failed: true }, "mkdir: denied"),
        ];
        let card = |shown: bool| {
            let progress = Progress::Running {
                call: Underway {
                    doing: Some("Making the folder".into()),
                    shown,
                    ..Default::default()
                },
            };
            turn_card("r", 1, &run, Vec::new(), TurnView::Main, &progress).to_string()
        };
        let kept = card(true);
        assert!(
            kept.contains("<font color='grey'>●</font> Making the folder <font")
                && kept.contains("⎿ $ mkdir -p shots")
                && !kept.contains("Read 1 file")
                && !kept.contains("failed"),
            "{kept}"
        );
        // Words are on the screen under it, or the next step is: it is done.
        let done = card(false);
        assert!(
            done.contains("Read 1 file, ran 1 shell command · 1 failed")
                && !done.contains("Making the folder")
                && !done.contains("⎿ $ mkdir"),
            "{done}"
        );
    }

    /// A run of shell commands reads as what Claude Code says the one under
    /// way is doing, and for how long, with no "…"; beside searches, reads or
    /// server calls it is counted in the run's line.
    #[test]
    fn a_run_of_shell_commands_reads_as_what_the_one_under_way_is_doing() {
        let progress = |elapsed: u64| Progress::Running {
            call: Underway {
                doing: Some("Waiting for emulator boot and checking installed app".into()),
                elapsed: Some(Duration::from_secs(elapsed)),
                ended: false,
                shown: false,
            },
        };
        let lone = vec![
            entry(EntryKind::Assistant, "Booting a second emulator."),
            tool("Bash", "adb -s emulator-5556 wait-for-device"),
        ];
        let card = |run: &[Entry], progress: Progress| {
            texts(&turn_card(
                "r",
                1,
                run,
                Vec::new(),
                TurnView::Main,
                &progress,
            ))
        };
        let call = "<font color='grey'>⎿ $ adb -s emulator-5556 wait-for-device</font>";
        assert_eq!(
            card(&lone, progress(169))[1..],
            [format!(
                "<font color='grey'>●</font> Waiting for emulator boot and checking installed app · 2m 49s\n{call}"
            )]
        );
        // Under two seconds, no time yet.
        assert_eq!(
            card(&lone, progress(1))[1],
            format!(
                "<font color='grey'>●</font> Waiting for emulator boot and checking installed app\n{call}"
            )
        );
        let beside = vec![
            tool("Grep", "TODO"),
            ok("a.rs:1"),
            tool("Bash", "adb -s emulator-5556 wait-for-device"),
        ];
        assert_eq!(
            card(&beside, progress(169))[0],
            format!(
                "<font color='grey'>●</font> Searching for 1 pattern, running 1 shell command…\n{call}"
            )
        );
        // After other shell commands, it still reads as what it is doing.
        let after = vec![
            tool("Bash", "adb install -r app-debug.apk"),
            ok("Success"),
            tool("TodoWrite", "Verify on the phone"),
            ok("Todos updated"),
            tool("Bash", "adb shell monkey -p com.flow.mobile 1"),
        ];
        assert_eq!(
            card(&after, progress(83))[0],
            "<font color='grey'>●</font> Waiting for emulator boot and checking installed app · 1m 23s\n\
             <font color='grey'>⎿ $ adb shell monkey -p com.flow.mobile 1</font>"
        );
    }

    /// The spinning mark keeps a slot of its own, so the words beside it
    /// start in the same place whichever frame the screen showed.
    #[test]
    fn the_working_line_keeps_its_mark_in_a_slot_of_its_own() {
        let tail = working_tail(&[
            "✢ Shimmying… (5s · ↓ 1.2k tokens)".to_owned(),
            "⎿  Tip: /btw asks a side question".to_owned(),
        ]);
        assert_eq!(tail.len(), 1);
        let columns = tail[0]["columns"].as_array().unwrap();
        assert_eq!(tail[0]["tag"], "column_set");
        assert_eq!(tail[0]["flex_mode"], "none");
        assert_eq!(columns[0]["width"], "16px");
        assert_eq!(
            columns[0]["elements"][0]["content"],
            "<font color='grey'>✢</font>"
        );
        assert_eq!(
            columns[1]["elements"][0]["content"],
            "<font color='grey'>Shimmying… (5s · ↓ 1.2k tokens)</font>\n\
             <font color='grey'>⎿  Tip: /btw asks a side question</font>"
        );
        // A line with no mark before it stays as it is.
        let plain = working_tail(&["Compacting conversation".to_owned()]);
        assert_eq!(plain[0]["tag"], "markdown");
    }

    /// What runs in the background stands at the card's foot as Claude Code
    /// lists it under its box: agents, how many it keeps out of sight, then
    /// workflows, each with its bar.
    #[test]
    fn background_work_shows_as_the_terminal_lists_it() {
        let agent = |name: &str, activity: &str, stats: &str| ClaudeScreensBackgroundAgent {
            name: name.into(),
            activity: activity.into(),
            stats: stats.into(),
        };
        let workflow = |name: &str, state, percent, stats: &str| ClaudeScreensBackgroundWorkflow {
            name: name.into(),
            state,
            percent,
            stats: stats.into(),
        };
        let tail = background_tail(&ClaudeScreensBackground {
            shells: 1,
            more_shells: 0,
            agents: vec![
                agent("general-purpose", "Check the docs", "6s · ↓ 1.2k tokens"),
                agent("code-review", "", "4s"),
            ],
            more_agents: 5,
            workflows: vec![
                workflow(
                    "audit_notes",
                    ClaudeScreensWorkflowState::Running,
                    85,
                    "8/9 · 49m06s · ↓ 2.2m tokens",
                ),
                workflow(
                    "recipe-check",
                    ClaudeScreensWorkflowState::Completed,
                    100,
                    "4/4 · 9s",
                ),
                workflow(
                    "tile-map",
                    ClaudeScreensWorkflowState::Failed,
                    50,
                    "2/4 · 8s",
                ),
                // A narrow terminal leaves no room for the numbers.
                workflow("garden-plan", ClaudeScreensWorkflowState::Running, 0, ""),
            ],
        });
        assert_eq!(tail.len(), 1, "one element, however many rows");
        let rows: Vec<&str> = tail[0]["content"].as_str().unwrap().lines().collect();
        assert_eq!(
            rows,
            [
                "<font color='grey'>◯ general-purpose · Check the docs · 6s · ↓ 1.2k tokens</font>",
                "<font color='grey'>◯ code-review · 4s</font>",
                "<font color='grey'>↓ 5 more</font>",
                "<font color='grey'>◯</font> <font color='grey'>audit\\_notes</font> \
                 ▰▰▰▰▰▰▰▰<font color='grey'>▱▱</font> \
                 <font color='grey'>8/9 · 49m06s · ↓ 2.2m tokens</font>",
                "<font color='green'>◯</font> <font color='grey'>recipe-check</font> \
                 ▰▰▰▰▰▰▰▰▰▰ <font color='grey'>4/4 · 9s</font> <font color='green'>✓</font>",
                "<font color='red'>◯</font> <font color='grey'>tile-map</font> \
                 ▰▰▰▰▰<font color='grey'>▱▱▱▱▱</font> <font color='grey'>2/4 · 8s</font> \
                 <font color='red'>!</font>",
                "<font color='grey'>◯</font> <font color='grey'>garden-plan</font> \
                 <font color='grey'>▱▱▱▱▱▱▱▱▱▱</font>",
            ]
        );
        // Claude Code only counts shell commands, and lists none.
        let shells = ClaudeScreensBackground {
            shells: 2,
            ..ClaudeScreensBackground::NONE
        };
        assert!(background_tail(&shells).is_empty());
    }

    #[test]
    fn a_turn_keeps_its_thinking_text_and_tool_output() {
        let run = vec![
            entry(EntryKind::Thinking, "Check the status first."),
            entry(EntryKind::Assistant, "Looking."),
            tool("Bash", "git status"),
            entry(EntryKind::ToolResult { failed: false }, "nothing to commit"),
            tool("Read", "src/main.rs"),
            entry(EntryKind::ToolResult { failed: true }, "no such file"),
            entry(EntryKind::Assistant, "Done."),
        ];
        let card = turn_card("r", 1, &run, Vec::new(), TurnView::Main, &Progress::Ended);
        let elements = card["body"]["elements"].as_array().unwrap();
        assert_eq!(elements.len(), 4);
        assert_eq!(
            elements[0]["content"],
            "<font color='grey'>*Check the status first.*</font>"
        );
        assert_eq!(elements[1]["content"], "Looking.");
        // As Claude Code folds it: its parts in its order, then the failure.
        assert_eq!(
            texts(&card)[2],
            "Read 1 file, ran 1 shell command · 1 failed"
        );
        assert_eq!(elements[3]["content"], "Done.");
        // The calls and their output are not in the card until the line is
        // tapped: the tap asks for that fold, open.
        assert!(!card.to_string().contains("nothing to commit"));
        let open = TurnView::Open {
            at: 2,
            page: 0,
            back: None,
            alone: false,
        };
        assert_eq!(
            taps(elements),
            [json!({ "topic": "r", "turn": 1, "view": open })]
        );
        let opened = turn_card("r", 1, &run, Vec::new(), open, &Progress::Ended);
        let calls = opened.to_string();
        assert!(calls.contains("Bash  git status"));
        assert!(
            calls.contains("nothing to commit"),
            "tool output is folded, not dropped"
        );
        assert!(calls.contains("Failed:\\n```\\nno such file"));
        // It opens under its line, and the turn stays around it.
        let shown = opened["body"]["elements"].as_array().unwrap();
        assert_eq!(shown[1]["content"], "Looking.");
        assert_eq!(shown.last().unwrap()["content"], "Done.");
        assert_eq!(
            shown[2]["elements"][0]["content"],
            format!("Read 1 file, ran 1 shell command · 1 failed{FOLDS}")
        );
        // A tap on the open line folds it: the card is as it was.
        assert_eq!(
            taps(shown),
            [json!({ "topic": "r", "turn": 1, "view": "Main" })]
        );
        let folded = turn_card("r", 1, &run, Vec::new(), TurnView::Main, &Progress::Ended);
        assert_eq!(folded, card);
        // A card from before a tap opened one fold asks for a page of the
        // whole output: it is drawn again, folded, with lines that open.
        let old = turn_card(
            "r",
            1,
            &run,
            Vec::new(),
            TurnView::Output(0),
            &Progress::Ended,
        );
        assert_eq!(old, card);
        let plain = turn_markdown(&run);
        assert!(plain.contains("Check the status first.") && plain.contains("nothing to commit"));
    }

    /// However big the exchanges, the history card fits a message wherever
    /// it stands, and every page of every exchange can be reached, those of
    /// its tool output too.
    #[test]
    fn a_history_card_fits_at_every_spot() {
        let mut entries = Vec::new();
        for n in 0..12 {
            entries.push(entry(
                EntryKind::User,
                &format!("question {n}\n").repeat(400),
            ));
            entries.push(entry(EntryKind::Thinking, &"a thought ".repeat(2000)));
            entries.push(tool("Bash", "cargo test"));
            entries.push(entry(
                EntryKind::ToolResult { failed: false },
                &"ok line\n".repeat(20_000),
            ));
            entries.push(entry(
                EntryKind::Assistant,
                &format!("answer {n} ").repeat(3000),
            ));
        }
        let exchanges = exchanges("om_root", &entries);
        assert_eq!(exchanges.len(), 12);
        let mut spots = vec![None];
        for (e, x) in exchanges.iter().enumerate() {
            assert!(
                x.pages.len() > 2,
                "an exchange this big has pages to step through"
            );
            spots.extend((0..x.pages.len()).map(|p| Some((e, HistoryPage::Words(p)))));
            // Its tool output is not in its own pages: one line opens it.
            let all: Vec<Value> = x.pages.concat();
            assert!(!all.iter().any(|el| el.to_string().contains("ok line")));
            assert_eq!(
                taps(&all),
                [
                    json!({ "topic": "om_root", "history": [e, { "open": 1, "page": 0, "back": null }] })
                ]
            );
            assert_eq!(x.held.keys().copied().collect::<Vec<_>>(), [1]);
        }
        let card_at = |spot: Option<Spot>| {
            let card = history_card("om_root", &exchanges, spot);
            let weight = card.to_string().len();
            assert!(weight <= 30 * 1024, "{spot:?}: {weight} bytes");
            let count = element_count(card["body"]["elements"].as_array().unwrap());
            assert!(count <= 200, "{spot:?}: {count} elements");
            card
        };
        let spot_of = |tap: &Value| -> Option<Spot> {
            serde_json::from_value(tap["history"].clone()).unwrap()
        };
        let mut opened = 0;
        for spot in spots {
            let card = card_at(spot);
            // Every line that opens, on every page of what it holds: the
            // whole of that fold, nothing of another, in a card that fits.
            for tap in taps(card["body"]["elements"].as_array().unwrap()) {
                let mut all = String::new();
                let mut next = Some(tap);
                let mut first = None;
                while let Some(tap) = next {
                    let open = card_at(spot_of(&tap));
                    next = button(&open, "Next ›");
                    all.push_str(&open.to_string());
                    first.get_or_insert(open);
                }
                assert_eq!(all.matches("ok line").count(), 20_000, "{spot:?}");
                // Folding it shows the card it was opened from.
                let first = first.unwrap();
                let close = taps(first["body"]["elements"].as_array().unwrap())
                    .into_iter()
                    .find(|tap| !tap["history"][1]["open"].is_u64())
                    .expect("the open line folds");
                assert_eq!(spot_of(&close), spot.filter(|_| spot_of(&close).is_some()));
                assert_eq!(card_at(spot_of(&close)), card, "{spot:?}");
                opened += 1;
            }
        }
        assert_eq!(
            opened, 12,
            "each exchange's fold, from the page its line is on"
        );
    }

    /// A fold in an earlier conversation's card opens under its line, where
    /// it stands (the first exchange, the one picked between, the last),
    /// and the rest of the card stays as it was.
    #[test]
    fn a_history_fold_opens_under_its_line() {
        let mut entries = Vec::new();
        for n in 0..5 {
            entries.push(entry(EntryKind::User, &format!("question {n}")));
            entries.push(tool("Bash", &format!("check {n}")));
            entries.push(ok(&format!("output of check {n}")));
            entries.push(entry(EntryKind::Assistant, &format!("answer {n}")));
        }
        let exchanges = exchanges("om_root", &entries);
        let middle = Some((2, HistoryPage::Words(0)));
        let closed = history_card("om_root", &exchanges, middle);
        let shown = closed["body"]["elements"].as_array().unwrap();
        // Three lines open: the first exchange's, the picked one's, the last's.
        let lines = taps(shown);
        assert_eq!(
            lines,
            [0, 2, 4].map(|e| json!({ "topic": "om_root",
                "history": [e, { "open": 0, "page": 0, "back": [2, 0] }] }))
        );
        for (n, e) in [0, 2, 4].into_iter().enumerate() {
            let spot: Option<Spot> = serde_json::from_value(lines[n]["history"].clone()).unwrap();
            let open = history_card("om_root", &exchanges, spot);
            let text = open.to_string();
            assert!(text.contains(&format!("output of check {e}")), "{e}");
            assert_eq!(text.matches("output of check").count(), 1, "only that one");
            // The exchange picked between stays, with its buttons.
            assert!(text.contains("3 of 5") && text.contains("answer 2"));
            let opened = open["body"]["elements"].as_array().unwrap();
            assert_eq!(opened.len(), shown.len() + 1, "its output, in one element");
            let at = opened
                .iter()
                .position(|el| el.to_string().contains("output of check"))
                .unwrap();
            assert_eq!(
                opened[at - 1]["elements"][0]["content"],
                format!("Ran 1 shell command{FOLDS}")
            );
            assert_eq!(opened[..at - 1], shown[..at - 1]);
            assert_eq!(opened[at + 1..], shown[at..]);
            // A tap on the open line folds it: the card is as it was.
            assert_eq!(
                opened[at - 1]["behaviors"][0]["value"],
                json!({ "topic": "om_root", "history": [2, 0] })
            );
        }
        // With nothing picked between, a fold opens and folds the same way.
        let folded = history_card("om_root", &exchanges, None);
        let line = &taps(folded["body"]["elements"].as_array().unwrap())[1];
        assert_eq!(
            line["history"],
            json!([4, { "open": 0, "page": 0, "back": null }])
        );
        let spot: Option<Spot> = serde_json::from_value(line["history"].clone()).unwrap();
        let open = history_card("om_root", &exchanges, spot);
        assert!(open.to_string().contains("output of check 4"));
        let close = taps(open["body"]["elements"].as_array().unwrap())
            .into_iter()
            .find(|tap| tap["history"].is_null())
            .expect("the open line folds");
        assert_eq!(close, json!({ "topic": "om_root", "history": null }));

        // A card from before a tap opened one fold asks for a page of an
        // exchange's whole output: it shows that exchange, folded.
        let old = Some((2, HistoryPage::Output { output: 1 }));
        assert_eq!(history_card("om_root", &exchanges, old), closed);
        let old = Some((0, HistoryPage::Output { output: 0 }));
        assert_eq!(history_card("om_root", &exchanges, old), folded);
    }

    /// A spot an earlier build saved or put on a button still reads: a
    /// number is one of the exchange's own pages.
    #[test]
    fn a_history_spot_reads_as_it_was_written_before() {
        let spot: Option<Spot> = serde_json::from_value(json!([2, 1])).unwrap();
        assert_eq!(spot, Some((2, HistoryPage::Words(1))));
        let spot: Option<Spot> = serde_json::from_value(json!([2, { "output": 4 }])).unwrap();
        assert_eq!(spot, Some((2, HistoryPage::Output { output: 4 })));
        let open = HistoryPage::Open {
            open: 3,
            page: 1,
            back: Some((4, 2)),
        };
        let written = json!([2, { "open": 3, "page": 1, "back": [4, 2] }]);
        assert_eq!(serde_json::to_value(Some((2, open))).unwrap(), written);
        let spot: Option<Spot> = serde_json::from_value(written).unwrap();
        assert_eq!(spot, Some((2, open)));
        let spot: Option<Spot> =
            serde_json::from_value(json!([2, { "open": 3, "page": 0, "back": null }])).unwrap();
        let folded_around = HistoryPage::Open {
            open: 3,
            page: 0,
            back: None,
        };
        assert_eq!(spot, Some((2, folded_around)));
        assert_eq!(
            serde_json::to_value(Some((2, HistoryPage::Words(1)))).unwrap(),
            json!([2, 1])
        );
        let folded: Option<Spot> = serde_json::from_value(Value::Null).unwrap();
        assert_eq!(folded, None);
    }

    /// What a fold holds adds nothing to the card: a turn with a great deal
    /// of tool output weighs what its words and its lines weigh. Every part
    /// of the output opens from a line, on the page it starts on.
    #[test]
    fn a_folds_output_is_not_in_the_card_until_it_is_tapped() {
        let mut run = Vec::new();
        for n in 0..6 {
            run.push(entry(EntryKind::Assistant, &format!("Step {n}.")));
            run.push(tool("Bash", &format!("check {n}")));
            run.push(ok(&format!("line of check {n}\n").repeat(3000)));
            run.push(tool("WebFetch", &format!("https://example.com/{n}")));
            run.push(ok(&format!("page {n}\nits words\n").repeat(40)));
        }
        run.push(entry(
            EntryKind::Compacted { automatic: true },
            &"what was done so far.\n".repeat(600),
        ));
        run.push(entry(EntryKind::Assistant, "Done."));
        let card = turn_card("r", 7, &run, Vec::new(), TurnView::Main, &Progress::Ended);
        let text = card.to_string();
        assert!(text.len() < 6 * 1024, "{} bytes", text.len());
        assert!(text.contains("Step 0.") && text.contains("Done."));
        assert!(!text.contains("line of check") && !text.contains("what was done so far"));
        assert!(
            !text.contains("\"tag\":\"button\""),
            "no button in the main view"
        );
        // Thirteen lines open: six runs, six calls alone, the compaction.
        let elements = card["body"]["elements"].as_array().unwrap();
        let taps = taps(elements);
        assert_eq!(taps.len(), 13);
        assert_eq!(folds(&run).len(), 13, "every fold opens from a line");
        // Each opens on what it holds, whole, and on nothing another holds.
        let holds = |tap: &Value, words: &str, whole: &str, times: usize| {
            assert_eq!((&tap["topic"], &tap["turn"]), (&json!("r"), &json!(7)));
            let pages = opened_pages(&run, tap);
            let all: String = pages.iter().map(Value::to_string).collect();
            assert!(pages[0].to_string().contains(words), "{words}");
            assert_eq!(all.matches(whole).count(), times, "{whole}");
            for other in ["line of check", "its words", "what was done so far"] {
                assert!(other == whole || !all.contains(other), "{words}: {other}");
            }
            // Around the open fold, the turn is as it was.
            for page in &pages {
                let text = page.to_string();
                assert!(text.contains("Step 0.") && text.contains("Done."));
                assert_eq!(text.matches(FOLDS.trim()).count(), 1, "one fold is open");
            }
            // Folding it shows the card it was opened from.
            let close = self::taps(pages[0]["body"]["elements"].as_array().unwrap())
                .into_iter()
                .find(|tap| tap["view"] == "Main")
                .expect("the open line folds");
            let folded = turn_card("r", 7, &run, Vec::new(), view_of(&close), &Progress::Ended);
            assert_eq!(folded, card);
        };
        for n in 0..6 {
            holds(
                &taps[2 * n],
                &format!("Bash  check {n}"),
                "line of check",
                3000,
            );
            holds(
                &taps[2 * n + 1],
                &format!("https://example.com/{n}"),
                "its words",
                40,
            );
        }
        holds(
            &taps[12],
            "what was done so far",
            "what was done so far",
            600,
        );
        assert!(
            opened_pages(&run, &taps[0]).len() > 2,
            "a long fold takes pages of its own"
        );
    }

    /// Opening a fold changes only that fold: taken out again, what it
    /// added leaves the card it was opened from, but for the mark on its
    /// line and what the line asks for.
    #[test]
    fn opening_a_fold_leaves_the_rest_of_the_card_alone() {
        let run = vec![
            entry(EntryKind::Assistant, "First."),
            tool("Bash", "ls"),
            ok("a.rs"),
            entry(EntryKind::Assistant, "Then."),
            tool("Bash", "cargo test"),
            ok("test result: ok"),
            entry(EntryKind::Assistant, "Done."),
        ];
        let tail = working_tail(&["✽ Processing… (9s)".to_owned()]);
        let closed = turn_card("r", 1, &run, tail.clone(), TurnView::Main, &running());
        let closed = closed["body"]["elements"].as_array().unwrap();
        let open = TurnView::Open {
            at: 4,
            page: 0,
            back: None,
            alone: false,
        };
        let opened = turn_card("r", 1, &run, tail, open, &running());
        let opened = opened["body"]["elements"].as_array().unwrap();
        assert_eq!(opened.len(), closed.len() + 1, "its output, in one element");
        assert_eq!(opened[..3], closed[..3]);
        assert_eq!(
            opened[3]["elements"][0]["content"],
            format!("Ran 1 shell command{FOLDS}")
        );
        assert!(opened[4].to_string().contains("test result: ok"));
        assert!(!opened[4].to_string().contains("a.rs"), "not the other run");
        assert_eq!(opened[5..], closed[4..], "the words after it, and the tail");
        // A tap on another line opens that one, and this one is folded.
        let other = view_of(&taps(opened)[0]);
        assert_eq!(
            other,
            TurnView::Open {
                at: 1,
                page: 0,
                back: None,
                alone: false,
            }
        );
        let other = turn_card("r", 1, &run, Vec::new(), other, &running()).to_string();
        assert!(other.contains("a.rs") && !other.contains("test result: ok"));
    }

    /// The step under way opens under its call, and stays open as the run
    /// grows. A fold that is gone (the log took the turn back) leaves the
    /// card as it was.
    #[test]
    fn the_step_under_way_opens_under_its_call() {
        let mut run = vec![
            entry(EntryKind::Assistant, "Building."),
            tool("Bash", "ls"),
            ok("a.rs"),
            tool("Bash", "cargo build"),
        ];
        let open = TurnView::Open {
            at: 1,
            page: 0,
            back: None,
            alone: false,
        };
        let card = turn_card("r", 1, &run, Vec::new(), open, &running());
        let shown = card["body"]["elements"].as_array().unwrap();
        let line = shown[1]["elements"][0]["content"].as_str().unwrap();
        assert!(
            line.starts_with(&format!(
                "<font color='grey'>●</font> Running 2 shell commands…{FOLDS}\n"
            )) && line.ends_with("<font color='grey'>⎿ $ cargo build</font>"),
            "{line}"
        );
        assert!(shown[2].to_string().contains("a.rs"));
        run.push(ok("Finished"));
        let grown = turn_card("r", 1, &run, Vec::new(), open, &running()).to_string();
        assert!(grown.contains("a.rs") && grown.contains("Finished"));

        let gone = TurnView::Open {
            at: 9,
            page: 0,
            back: None,
            alone: false,
        };
        assert_eq!(
            turn_card("r", 1, &run, Vec::new(), gone, &running()),
            turn_card("r", 1, &run, Vec::new(), TurnView::Main, &running())
        );
    }

    /// A workflow as the core reads its call: what it does, then the script
    /// Claude Code wrote for it, `lines` long.
    fn workflow(lines: usize) -> Entry {
        let script: Vec<String> = (0..lines)
            .map(|n| format!("await agent(`Check recipe {n}`, {{ label: \"recipe-{n}\" }})"))
            .collect();
        tool(
            "Workflow",
            &format!("Draft the release notes\n\nScript:\n{}", script.join("\n")),
        )
    }

    /// A workflow's line is what it does, as the terminal draws it, over
    /// what became of the call. Its script runs to hundreds of lines and is
    /// not in the card: a tap on the line pages through all of it.
    #[test]
    fn a_workflows_script_opens_behind_its_line() {
        let run = vec![
            entry(EntryKind::Assistant, "Starting it."),
            workflow(600),
            ok("Running in background"),
            entry(EntryKind::Assistant, "It checks every recipe."),
            entry(
                EntryKind::Turn { at_millis: None },
                "Waiting for 1 dynamic workflow to finish",
            ),
        ];
        let card = turn_card("r", 7, &run, Vec::new(), TurnView::Main, &Progress::Ended);
        assert_eq!(
            texts(&card),
            [
                "Starting it.",
                "<font color='green'>●</font> **Workflow**(Draft the release notes)\n\
                 <font color='grey'>⎿ Running in background</font>",
                "It checks every recipe.",
                // It is not done: the line says what it waits for, no time.
                "<font color='grey'>✻ Waiting for 1 dynamic workflow to finish</font>",
            ]
        );
        assert!(!card.to_string().contains("await agent"));

        let taps = taps(card["body"]["elements"].as_array().unwrap());
        assert_eq!(taps.len(), 1);
        let pages = opened_pages(&run, &taps[0]);
        assert!(pages.len() > 1);
        let all: String = pages.iter().map(Value::to_string).collect();
        assert_eq!(all.matches("await agent(").count(), 600, "every line, once");
        assert!(all.contains("Check recipe 599"));
        for page in &pages {
            let shown = texts(page);
            assert!(
                shown.first().is_some_and(|text| text == "Starting it.")
                    && shown
                        .last()
                        .is_some_and(|text| text.contains("Waiting for 1")),
                "the turn stays around the open script"
            );
        }

        // A post has nothing to tap, so the script is in it.
        let post = turn_markdown(&run);
        assert!(post.contains("**Workflow**(Draft the release notes)"));
        assert_eq!(post.matches("await agent(").count(), 600);
    }

    /// The step on the screen is the workflow the log just wrote, so the
    /// card shows it once.
    #[test]
    fn a_workflow_on_the_screen_is_found_in_the_log_by_what_it_does() {
        let logged = vec![workflow(3)];
        let starting = step("Workflow(Draft the release notes)", &[]);
        assert!(is_last_call(&logged, None, &starting));
        let other = step("Workflow(Check the recipes)", &[]);
        assert!(!is_last_call(&logged, None, &other));
    }

    /// A monitor's line is what it watches, as the terminal draws it; the
    /// command it runs opens under it.
    #[test]
    fn a_monitors_command_opens_behind_its_line() {
        let run = vec![
            tool("Monitor", "Watch the build log\ntail -f build.log"),
            ok("Monitor started (task b1, expires in 1m unless the source ends first)."),
        ];
        let card = turn_card("r", 7, &run, Vec::new(), TurnView::Main, &Progress::Ended);
        assert_eq!(
            texts(&card),
            [
                "<font color='green'>●</font> **Monitor**(Watch the build log)\n\
              <font color='grey'>⎿ Monitor started (task b1, expires in 1m unless the source ends first).</font>"
            ]
        );
        let tap = &taps(card["body"]["elements"].as_array().unwrap())[0];
        assert!(
            opened_pages(&run, tap)[0]
                .to_string()
                .contains("tail -f build.log")
        );
    }

    #[test]
    fn an_agents_prompt_shows_inside_its_panel_not_in_the_title() {
        let run = [
            tool(
                "Agent",
                "Read the API docs\n\nPrompt:\nList the body fields.",
            ),
            entry(
                EntryKind::ToolResult { failed: false },
                "Done (5 tool uses)",
            ),
        ];
        assert_eq!(tools_title(&run), "Ran agent · Read the API docs");
        let text = tools_text(&run);
        assert!(text.starts_with("**Agent  Read the API docs**"));
        assert!(text.contains("List the body fields."));
    }

    /// A turn of hundreds of short tool runs stays within Feishu's 200
    /// elements a card, in every view.
    #[test]
    fn a_turn_of_many_runs_stays_within_feishus_elements() {
        let mut run = Vec::new();
        for n in 0..150 {
            run.push(entry(EntryKind::Assistant, &format!("Step {n}.")));
            run.push(tool("Bash", &format!("check {n}")));
            run.push(entry(EntryKind::ToolResult { failed: false }, "ok"));
        }
        let open = |at: usize, back: Option<usize>| TurnView::Open {
            at,
            page: 0,
            back,
            alone: false,
        };
        let views = [
            TurnView::Main,
            TurnView::MainPage(0),
            TurnView::MainPage(2),
            TurnView::Output(0),
            open(1, None),
            open(220, Some(2)),
            open(448, None),
        ];
        for view in views {
            let card = turn_card("om_root", 1, &run, Vec::new(), view, &Progress::Ended);
            let elements = card["body"]["elements"].as_array().unwrap();
            let count = element_count(elements);
            assert!(count <= 200, "{view:?}: {count} elements");
            assert!(card.to_string().len() <= 30 * 1024);
        }
    }

    #[test]
    fn a_turn_ends_with_its_time_as_claude_code_writes_it() {
        use chrono::FixedOffset;
        let zone = FixedOffset::east_opt(8 * 3600).unwrap();
        let at = zone.with_ymd_and_hms(2026, 11, 16, 18, 5, 0).unwrap();
        let later = |d: u32, h: u32| zone.with_ymd_and_hms(2026, 11, d, h, 0, 0).unwrap();
        assert_eq!(done_time(at, later(16, 23)), "6:05 PM");
        assert_eq!(done_time(at, later(17, 1)), "Monday 6:05 PM");
        assert_eq!(done_time(at, later(22, 9)), "Monday 6:05 PM");
        assert_eq!(done_time(at, later(23, 9)), "Monday, Nov 16, 6:05 PM");
        let card = turn_cards(&[
            entry(EntryKind::Assistant, "Done."),
            entry(EntryKind::Turn { at_millis: None }, "Brewed for 45m 15s"),
        ]);
        assert!(card[0].to_string().contains("✻ Brewed for 45m 15s"));
    }

    #[test]
    fn long_thinking_shows_whole_and_unfolded() {
        let long = format!("Step one.\n\n{}", "consider ".repeat(4000));
        let elements = thinking(&long, PART_TEXT);
        assert!(elements.len() >= 3);
        assert!(
            elements.iter().all(|e| e["tag"] == "markdown"),
            "never folded"
        );
        assert_eq!(elements[0]["content"], "<font color='grey'>Thinking</font>");
        let joined: String = elements[1..]
            .iter()
            .map(|e| e["content"].as_str().unwrap())
            .collect();
        assert_eq!(
            joined.matches("consider").count(),
            4000,
            "every word is kept"
        );
    }

    #[test]
    fn a_long_answer_spreads_over_cards() {
        let paragraph = "word ".repeat(1000);
        let long = [paragraph.as_str(); 20].join("\n\n");
        let cards = turn_cards(&[entry(EntryKind::Assistant, &long)]);
        assert!(cards.len() >= 4);
        for card in &cards {
            assert!(card.to_string().len() < 30 * 1024);
        }
        let words: usize = cards
            .iter()
            .map(|c| c.to_string().matches("word").count())
            .sum();
        assert_eq!(words, 20_000);
    }

    #[test]
    fn huge_tool_output_spreads_over_pages() {
        let output: String = (0..20_000)
            .map(|n| format!("line {n} \"quoted\"\n"))
            .collect();
        let run = vec![
            tool("Bash", "seq"),
            entry(EntryKind::ToolResult { failed: false }, &output),
        ];
        let card = turn_card("r", 7, &run, Vec::new(), TurnView::Main, &Progress::Ended);
        let tap = &taps(card["body"]["elements"].as_array().unwrap())[0];
        let pages = opened_pages(&run, tap);
        assert!(pages.len() > 1);
        let all: String = pages.iter().map(Value::to_string).collect();
        assert_eq!(
            all.matches("\\\"quoted\\\"").count(),
            20_000,
            "every line, once"
        );
        assert!(all.contains("line 19999"));
        // Each page steps back, and folds.
        let last = pages.last().unwrap();
        assert!(button(last, "‹ Previous").is_some());
        assert_eq!(button(last, "Fold").unwrap()["view"], "Main");
    }

    #[test]
    fn a_cut_never_lands_inside_a_code_block() {
        let code: String = (0..400).map(|n| format!("line {n}\n")).collect();
        let text = format!("Intro\n\n```rust\n{code}```\n\nOutro\n");
        let parts = split_markdown(&text, 1000);
        assert!(parts.len() > 2);
        for part in &parts {
            let fences = part
                .lines()
                .filter(|l| l.trim_start().starts_with("```"))
                .count();
            assert_eq!(fences % 2, 0, "unbalanced fence in {part:?}");
        }
        assert!(parts.concat().contains("Outro"));
    }

    #[test]
    fn a_line_longer_than_a_part_is_cut_between_characters() {
        let line = "é".repeat(3000);
        let parts = split_markdown(&line, 1000);
        assert!(parts.iter().all(|p| p.len() <= 1000));
        assert_eq!(parts.concat(), line);
    }

    #[test]
    fn fences_outlast_the_backticks_inside() {
        assert_eq!(fenced("a ```b``` c"), "````\na ```b``` c\n````");
    }
}
