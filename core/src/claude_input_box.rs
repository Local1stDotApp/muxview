use crate::prelude::*;

/// Claude Code's own input box, read off its screen; Codex's box is read into
/// the same shape (`CodexScreens::input_box`) and emptied the same way.
///
/// Herdr types a message after whatever the box already holds, and Claude
/// Code puts a message back in the box when it is stopped before it answers.
/// A message sent from the phone after a stop would go out with the stopped
/// one in front of it, so the box is read, and emptied, before each message.
///
/// Claude Code 2.1.3xx draws the box as a `❯` line between two full-width
/// rules above its footer, with the lines after the first indented by two
/// spaces (see `ClaudeBoxEdges`). An empty box may show a hint in dim text
/// (`❯ Try "how does <filepath> work?"`) or the next message Claude Code
/// suggests, which the ANSI read tells apart from typed text.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClaudeInputBox {
    /// What the box holds, a line break between its screen lines. A line the
    /// box wrapped reads as two, so this is close to what was typed, not it.
    pub text: String,
    /// Screen lines the text takes.
    pub lines: i32,
    /// The next message the agent suggests, in dim text in the empty box,
    /// which its Tab takes; None when the box holds nothing but a hint.
    pub suggestion: Option<String>,
}

impl ClaudeInputBox {
    /// Hints Claude Code puts in the box that are not typed text.
    const HINTS: &[&str] = &[
        "Press up to edit queued messages",
        "Taking your message back",
        Self::TO_AGENT,
    ];

    /// How the hint starts in the box of one of the session's agents, which
    /// takes a message to that agent: `Message @seed-check…`.
    const TO_AGENT: &str = "Message @";

    /// The required fields; `suggestion` starts as `None`.
    pub fn new(text: &str, lines: i32) -> Self {
        ClaudeInputBox {
            text: text.to_string(),
            lines,
            suggestion: None,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// The box shows a paste or an image by a stand-in (`[Pasted text #2 +40
    /// lines]`, `[Image #1]`), or its lines out of sight by their number
    /// (`↑ 4 more`), not by their text.
    pub fn has_stand_ins(&self) -> bool {
        STAND_IN.is_match(&self.text)
    }

    /// Whether the box shows `typed`, as far as a screen can: wrapping moves
    /// line breaks and spaces, and a stand-in may hide any part.
    pub fn shows(&self, typed: &str) -> bool {
        let wanted = squeezed(typed);
        if wanted.is_empty() {
            return self.is_empty();
        }
        let stand_ins: Vec<_> = STAND_IN.find_iter(&self.text).collect();
        let (Some(first), Some(last)) = (stand_ins.first(), stand_ins.last()) else {
            return squeezed(&self.text) == wanted;
        };
        let head = squeezed(&self.text[..first.start()]);
        let tail = squeezed(&self.text[last.end()..]);
        text::utf16_len(&wanted) >= text::utf16_len(&head) + text::utf16_len(&tail)
            && wanted.starts_with(&head)
            && wanted.ends_with(&tail)
    }

    /// Keys that empty the box: to the end of the line, then each line cut back
    /// to its start and joined to the one above. Spare presses do nothing on an
    /// empty box. (Ctrl+C would empty it at once, but it also arms "Press
    /// Ctrl-C again to exit".)
    pub fn clearing_keys(&self) -> Vec<String> {
        let mut keys = vec!["ctrl+e".to_string()];
        for _ in 0..self.lines.max(1) {
            keys.push("ctrl+u".to_string());
            keys.push("backspace".to_string());
        }
        keys.push("ctrl+u".to_string());
        keys
    }

    /// Keys that empty Claude Code's box where `clearing_keys` left something:
    /// the desk had the cursor on a line further up. They cut each line after it
    /// back to the cursor, joined to the one it is on.
    pub fn clearing_keys_again(&self) -> Vec<String> {
        let mut keys = self.clearing_keys();
        keys.extend(vec!["ctrl+k".to_string(); 2 * self.lines.max(1) as usize]);
        keys
    }

    /// What to type so the Enter after it sends `text`. While the cursor sits
    /// on an `@` path to a file that exists, Claude Code offers to complete
    /// it, and Enter takes the completion, so a message that ends on a
    /// mention (an attached image's `@/tmp/…`) stayed in the box. A space
    /// after it closes the offer; the log keeps the message without the
    /// space.
    pub fn submittable(text: &str) -> String {
        let Some(last) = text.chars().next_back() else {
            return text.to_string();
        };
        if last.is_whitespace() {
            return text.to_string();
        }
        // The last word after the last run of ASCII whitespace.
        let word = text
            .rsplit(|c: char| c.is_ascii_whitespace())
            .next()
            .unwrap_or(text);
        if word.starts_with('@') {
            format!("{text} ")
        } else {
            text.to_string()
        }
    }

    /// Dim text in an empty box that Claude Code offers as the next message
    /// (2.1.337 calls it a prompt suggestion), or None for one of the hints
    /// it shows there instead: the example a new session starts with (`Try
    /// "refactor <filepath>"`), which its Tab doesn't take, and the notes
    /// about queued messages, a message being taken back or a teammate being
    /// viewed.
    pub fn suggestion(dim: &str) -> Option<String> {
        let text = AgentText::trim_spaces(dim);
        if text.is_empty() || text.starts_with("Try \"") {
            return None;
        }
        if Self::HINTS.iter().any(|hint| text.starts_with(hint)) {
            return None;
        }
        Some(text.to_string())
    }

    /// Whether a text in the box is one of Claude Code's own hints, read
    /// without the dim colour that tells it from what was typed: the example a
    /// new session starts with, or one of `HINTS`.
    pub(crate) fn is_hint(text: &str) -> bool {
        text.starts_with("Try \"") && text.ends_with('"')
            || Self::is_agent_hint(text)
            || Self::HINTS
                .iter()
                .any(|hint| text.trim_end_matches('…') == *hint)
    }

    /// Whether it is the hint in the box of one of the session's agents.
    pub(crate) fn is_agent_hint(text: &str) -> bool {
        let agent = text.trim_end().strip_prefix(Self::TO_AGENT);
        let agent = agent.and_then(|agent| agent.strip_suffix('…'));
        agent.is_some_and(|agent| !agent.is_empty() && !agent.contains(' '))
    }

    /// A screen read with `--format ansi`, without its styling.
    pub fn plain_text(screen: &str) -> String {
        screen
            .split('\n')
            .map(|line| StyledLine::new(line).plain)
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The box on a screen read with `--format ansi`; None when the screen
    /// shows no box (a dialog, a menu over it, another program).
    pub fn parse(screen: &str) -> Option<ClaudeInputBox> {
        let rows: Vec<StyledLine> = screen.split('\n').map(StyledLine::new).collect();
        let plain: Vec<&str> = rows.iter().map(|row| row.plain.as_str()).collect();
        let edges = ClaudeBoxEdges::find(&plain)?;
        if edges.bottom - edges.top <= 1 {
            return None;
        }
        let inside = &rows[edges.top + 1..edges.bottom];
        let first = inside.first()?;
        let above = ClaudeBoxEdges::out_of_sight(plain[edges.top], '↑');
        let below = ClaudeBoxEdges::out_of_sight(plain[edges.bottom], '↓');
        // `!` runs what follows it as a shell command. It is part of what the
        // box holds, and a box with nothing but that is not empty.
        let shell = first.plain.starts_with('!');
        if above == 0 && !shell && !first.plain.starts_with('❯') {
            return None;
        }

        // The prompt mark and the space after it (Claude Code draws a
        // no-break space).
        let start = if matches!(first.plain.chars().nth(1), Some(' ' | '\u{A0}')) {
            2
        } else {
            1
        };
        let mut texts = Vec::new();
        if above > 0 {
            texts.push(format!("↑ {above} more"));
        } else if shell {
            texts.push(format!("!{}", first.text(start)));
        } else {
            texts.push(first.text(start));
        }
        for row in &inside[usize::from(above == 0)..] {
            // Every line after the first sits under the text, two columns in.
            if !row.plain.is_empty()
                && !row.plain.chars().take(2).all(|c| c == ' ' || c == '\u{A0}')
            {
                return None;
            }
            texts.push(row.text(2));
        }
        // An empty box shows a hint or a suggested message in dim text, over
        // more than one line when it is long.
        if above == 0
            && !shell
            && first.is_dim_only(start)
            && inside[1..]
                .iter()
                .all(|row| row.plain.trim().is_empty() || row.is_dim_only(2))
        {
            let head = &first.plain[text::utf16_to_byte(&first.plain, start as usize)..];
            let shown = std::iter::once(head)
                .chain(inside[1..].iter().map(|row| row.plain.as_str()))
                .map(AgentText::trim_spaces)
                .filter(|text| !text.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            return Some(ClaudeInputBox {
                text: String::new(),
                lines: 1,
                suggestion: Self::suggestion(&shown),
            });
        }
        while texts.last().is_some_and(String::is_empty) {
            texts.pop();
        }
        if below > 0 {
            texts.push(format!("↓ {below} more"));
        }
        Some(ClaudeInputBox::new(
            &texts.join("\n"),
            above + inside.len() as i32 + below,
        ))
    }
}

/// Where Claude Code's input box stands on its screen: the lines its top and
/// its bottom edge are on.
///
/// An edge is a rule across the screen, and Claude Code writes into it: that
/// Ultracode is on, the session's name or the agent whose view is open, and
/// how much of a long message is out of sight (2.1.358):
///
/// ```text
/// ────────────────────────────────────────────── ultracode ─
/// ─── ↑ 5 more ─────────────────────── the-session's-name ─
///  a-name-that-is-longer-than-the-screen-has-room-for-is… ─
/// ─── ↓ 10 more ────────────────────────────────────────────
/// ```
///
/// Taken for anything but an edge, there is no box to find, and with it go the
/// footer, the working line, the work in the background and every switch made
/// through the box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClaudeBoxEdges {
    pub top: usize,
    pub bottom: usize,
}

impl ClaudeBoxEdges {
    /// What the box's first line starts with: the prompt, or the mark of a
    /// shell command.
    pub(crate) const PROMPT_MARKS: &[char] = &['❯', '!'];

    /// The prompt of versions before 2.1.
    const OLD_PROMPT_MARKS: &[char] = &['>'];

    /// What the empty box in the list of all sessions says.
    pub(crate) const NEW_SESSION_HINT: &str = "describe a task for a new session";

    /// What Claude Code draws at the left edge when it starts: the second line
    /// of its mark, before the model's name.
    pub(crate) const START_MARK: &str = "▝▜██";

    /// The box in a screen's `lines`, read without their styling; None when
    /// they show none.
    ///
    /// It is the lowest pair of edges with the message between them: a status
    /// line may draw rules of its own under the box, and a dialog has edges
    /// but no prompt. None too while something stands over it (see `covered`),
    /// as the box takes no keys then, and for the box of another view than the
    /// session's (see `is_session_list`).
    pub fn find<S: AsRef<str>>(lines: &[S]) -> Option<ClaudeBoxEdges> {
        match Self::with_prompt(lines) {
            Some(edges) => {
                let free = Self::covered(lines).is_none() && !Self::is_session_list(lines);
                free.then_some(edges)
            }
            None => Self::lowest(lines, Self::OLD_PROMPT_MARKS),
        }
    }

    /// Whether the screen shows Claude Code's list of all its sessions, which
    /// Left opens from an empty box while the session goes on behind it. The
    /// list has a box of its own, which starts a new session. Esc goes back
    /// once that is empty.
    ///
    /// ```text
    ///   Your session moved to the background · enter to open · esc to return …
    ///   …
    /// ──────────────────────────────────────────────────────────────
    /// ❯ describe a task for a new session
    /// ──────────────────────────────────────────────────────────────
    ///   enter to return · space to reply · ctrl+x to remove · ? for shortcuts
    /// ```
    pub fn is_session_list<S: AsRef<str>>(lines: &[S]) -> bool {
        let Some(edges) = Self::with_prompt(lines) else {
            return false;
        };
        let line = |at: usize| lines[at].as_ref();
        let mut footer = (edges.bottom + 1..lines.len())
            .map(line)
            .take_while(|line| !line.trim().is_empty());
        // A low window has no room for the keys, and a draft none for the
        // words in the box.
        line(edges.top + 1).contains(Self::NEW_SESSION_HINT)
            || footer
                .any(|line| line.contains("space to reply") || line.contains("enter to create"))
    }

    /// The lowest pair of edges with the prompt between them, whether or not
    /// something stands over it.
    pub fn with_prompt<S: AsRef<str>>(lines: &[S]) -> Option<ClaudeBoxEdges> {
        Self::lowest(lines, Self::PROMPT_MARKS)
    }

    /// The lowest pair of edges with a message behind one of `marks` between
    /// them.
    ///
    /// None when Claude Code started again under that: where it draws without
    /// the terminal's alternate screen, the box of a session that ended stays
    /// on the terminal, over the one started after it.
    fn lowest<S: AsRef<str>>(lines: &[S], marks: &[char]) -> Option<ClaudeBoxEdges> {
        let line = |at: usize| lines.get(at).map_or("", |line| line.as_ref());
        let edges: Vec<usize> = (0..lines.len())
            .filter(|&at| AgentScreenText::is_edge_line(line(at)))
            .collect();
        let holds_message =
            |top: usize| line(top + 1).starts_with(marks) || Self::out_of_sight(line(top), '↑') > 0;
        let found = edges
            .windows(2)
            .rev()
            .find(|pair| pair[1] - pair[0] > 1 && holds_message(pair[0]))?;
        let started = (found[1] + 1..lines.len()).any(|at| line(at).starts_with(Self::START_MARK));
        (!started).then_some(ClaudeBoxEdges {
            top: found[0],
            bottom: found[1],
        })
    }

    /// The lines a window needs at the least for the whole box, also with a
    /// message of a few lines in it.
    const ROWS_FOR_BOX: usize = 12;

    /// The edge under a message that a low window cuts off. How much of it is
    /// out of sight doesn't show: nine lines are more than such a window's box
    /// has, and the keys that clear them do nothing where there are fewer.
    const CUT: &str = "─── ↓ 9 more ───────";

    /// The screen with the box's lower edge. Claude Code draws for some eight
    /// lines at the least, and in a lower window, as a phone's keyboard leaves
    /// one behind, the box is cut off under its first line or two: it reads as
    /// a whole one with the edge put back, which says that there may be more of
    /// a message.
    pub fn closed(screen: String) -> String {
        let plain = ClaudeInputBox::plain_text(&screen);
        let lines: Vec<&str> = plain.trim_end().split('\n').collect();
        if lines.len() >= Self::ROWS_FOR_BOX || Self::with_prompt(&lines).is_some() {
            return screen;
        }
        let top = lines
            .iter()
            .rposition(|line| AgentScreenText::is_edge_line(line));
        let Some((first, more)) = top.and_then(|top| lines[top + 1..].split_first()) else {
            return screen;
        };
        let above = top.is_some_and(|top| Self::out_of_sight(lines[top], '↑') > 0);
        let typed = match first.strip_prefix(Self::PROMPT_MARKS) {
            Some(typed) => typed.trim_matches([' ', '\u{A0}']),
            // Scrolled to the end of a long message.
            None if above && first.starts_with("  ") => first.trim(),
            None => return screen,
        };
        // Not a row of a list the desk is on.
        let is_row = typed.starts_with(['●', '◯', '○', '⏺'])
            || !above && AgentScreenText::choice_number(first).is_some();
        if is_row
            || !more
                .iter()
                .all(|line| line.is_empty() || line.starts_with("  "))
        {
            return screen;
        }
        let empty =
            !above && more.is_empty() && (typed.is_empty() || ClaudeInputBox::is_hint(typed));
        let edge = if empty {
            "─".repeat(20)
        } else {
            Self::CUT.to_string()
        };
        format!("{}\n{edge}", screen.trim_end_matches('\n'))
    }

    /// How many lines of a long message an edge says are out of sight past
    /// it, with the `arrow` it points there with; 0 when it says nothing.
    fn out_of_sight(edge: &str, arrow: char) -> i32 {
        let said = edge.strip_prefix("─── ");
        let said = said.and_then(|said| said.strip_prefix(arrow));
        said.and_then(|said| said.trim_start().split(' ').next()?.parse().ok())
            .unwrap_or(0)
    }

    /// Where Claude Code draws without the terminal's alternate screen, what a
    /// slash command opens during a turn stands over the box, which stays on
    /// the screen but takes no keys: the line of its top edge, and that of the
    /// box's. None while the box is free.
    ///
    /// ```text
    /// ✽ Weeding… (4s · ↓ 40 tokens)
    ///
    /// ──────────────────────────────────────────────────────────
    ///   Switch model?
    ///   …
    ///   enter to confirm · esc to cancel
    ///
    /// ──────────────────────────────────────────────── ultracode ─
    /// ❯
    /// ──────────────────────────────────────────────────────────
    /// ```
    ///
    /// A side question's panel has no edge there: the line of its `/btw`.
    pub fn covered<S: AsRef<str>>(lines: &[S]) -> Option<(usize, usize)> {
        let top = Self::with_prompt(lines)?.top;
        if let Some(head) = Self::bare_side_panel(&lines[..top]) {
            return Some((head, top));
        }
        let is_edge = |line: &str| line.starts_with('─') && AgentScreenText::is_rule_line(line);
        let over = &lines[..top];
        let edge = over.iter().rposition(|line| is_edge(line.as_ref()))?;
        // The conversation starts its lines at the left edge.
        let mut shown = over[edge + 1..]
            .iter()
            .map(|line| line.as_ref())
            .filter(|line| !line.trim().is_empty())
            .peekable();
        shown.peek()?;
        shown
            .all(|line| line.starts_with("  "))
            .then_some((edge, top))
    }

    /// Where Claude Code draws without the terminal's alternate screen, the
    /// panel of a side question has no edge over it. It is the last thing in
    /// `lines` then, from its `/btw`, two columns in, down to its keys; the
    /// answer between them is set further in. The line it starts on.
    ///
    /// ```text
    ///   /btw is the shed red
    ///
    ///     Yes, since spring.
    ///
    ///   c to copy · f to fork · esc to close
    /// ```
    pub fn bare_side_panel<S: AsRef<str>>(lines: &[S]) -> Option<usize> {
        let line = |at: usize| lines[at].as_ref().trim_end();
        let last = (0..lines.len()).rev().find(|&at| !line(at).is_empty())?;
        let is_answer = |at: usize| line(at).is_empty() || line(at).starts_with("   ");
        // A narrow terminal wraps the keys.
        let keys = (0..=last).rev().take(4).take_while(|&at| !is_answer(at));
        let keys = keys.last()?;
        let is_head = |at: usize| {
            let head = line(at).strip_prefix("  ");
            head.is_some_and(ClaudeScreens::is_side_head)
        };
        let indented = (keys..=last).all(|at| line(at).starts_with("  "));
        let said: Vec<&str> = (keys..=last).map(|at| line(at).trim()).collect();
        if !indented || !ClaudeScreens::is_side_footer(&said.join(" ")) {
            return None;
        }
        let head = (0..keys).rev().find(|&at| !is_answer(at))?;
        is_head(head).then(|| {
            let heads = (0..=head).rev().take_while(|&at| is_head(at));
            heads.last().unwrap_or(head)
        })
    }

    /// The label at the right end of the box's top edge: the session's name,
    /// else `ultracode` while that is on. None when the edge has none.
    pub fn label(top_edge: &str) -> Option<&str> {
        let label = top_edge.trim_end().strip_suffix(" ─")?;
        let label = match label.rsplit_once('─') {
            Some((_, label)) => label,
            // What is out of sight is at the left end.
            None => label,
        };
        Some(label.trim()).filter(|label| !label.is_empty())
    }
}

// Codex shows a long paste as `[Pasted Content 1520 chars]`.
static STAND_IN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\[(?:Pasted text #[0-9]+(?: \+[0-9]+ lines)?|Pasted text|Pasted Content [0-9]+ chars|Image #[0-9]+)\]|(?m:\A↑ [0-9]+ more$|^↓ [0-9]+ more\z)",
    )
    .expect("STAND_IN is a valid pattern")
});

fn squeezed(text: &str) -> String {
    text.chars().filter(|&c| !c.is_whitespace()).collect()
}

/// `Char.isWhitespace()` on one UTF-16 unit: half of a surrogate pair is not.
fn is_whitespace_unit(unit: u16) -> bool {
    char::from_u32(u32::from(unit)).is_some_and(char::is_whitespace)
}

/// One screen line with its colours taken out, keeping which characters were
/// dim and which were in reverse video (Claude Code's cursor). Codex's
/// screens are read with it too (`CodexScreens::input_is_empty`).
/// `StyledLine::new` builds it from the raw line.
pub struct StyledLine {
    pub plain: String,
    dim: Vec<bool>,
    inverse: Vec<bool>,
    /// Drawn in the terminal's grey (bright black, `38;5;8` or `90`), as the
    /// Antigravity CLI draws the hint in an empty box.
    grey: Vec<bool>,
}

impl StyledLine {
    /// Reads one raw screen line. The flags are kept per UTF-16 unit; a half
    /// of a surrogate pair that an escape cut off reads as U+FFFD, one unit
    /// like it.
    pub fn new(raw: &str) -> Self {
        let raw: Vec<u16> = raw.encode_utf16().collect();
        let mut text: Vec<u16> = Vec::with_capacity(raw.len());
        let mut dim = Vec::with_capacity(raw.len());
        let mut inverse = Vec::with_capacity(raw.len());
        let mut grey = Vec::with_capacity(raw.len());
        let mut is_dim = false;
        let mut is_inverse = false;
        let mut is_grey = false;
        let mut index = 0;
        while index < raw.len() {
            let unit = raw[index];
            if unit != ESC {
                if unit != u16::from(b'\r') {
                    text.push(unit);
                    dim.push(is_dim);
                    inverse.push(is_inverse);
                    grey.push(is_grey);
                }
                index += 1;
                continue;
            }
            index += 1;
            let Some(&kind) = raw.get(index) else {
                break;
            };
            if kind == u16::from(b'[') {
                index += 1;
                let mut parameters: Vec<u16> = Vec::new();
                let mut last = None;
                while index < raw.len() {
                    let next = raw[index];
                    index += 1;
                    if (0x40..=0x7E).contains(&next) {
                        last = Some(next);
                        break;
                    }
                    parameters.push(next);
                }
                if last != Some(u16::from(b'm')) {
                    continue;
                }
                let parameters = String::from_utf16_lossy(&parameters);
                let codes: Vec<i32> = parameters
                    .split(';')
                    .map(|code| code.parse::<i32>().unwrap_or(0))
                    .collect();
                let mut at = 0;
                while at < codes.len() {
                    match codes[at] {
                        0 => {
                            is_dim = false;
                            is_inverse = false;
                            is_grey = false;
                        }
                        2 => is_dim = true,
                        22 => is_dim = false,
                        7 => is_inverse = true,
                        27 => is_inverse = false,
                        90 => is_grey = true,
                        30..=37 | 39 | 91..=97 => is_grey = false,
                        38 => {
                            is_grey =
                                at + 2 < codes.len() && codes[at + 1] == 5 && codes[at + 2] == 8;
                            if let Some(&form) = codes.get(at + 1) {
                                at += colour_length(form);
                            }
                        }
                        // A colour; 5;n or 2;r;g;b follows.
                        48 | 58 => {
                            if let Some(&form) = codes.get(at + 1) {
                                at += colour_length(form);
                            }
                        }
                        _ => {}
                    }
                    at += 1;
                }
            } else if kind == u16::from(b']') {
                // A title or a link, up to BEL or ESC \.
                index += 1;
                while index < raw.len() {
                    let next = raw[index];
                    index += 1;
                    if next == 0x07 {
                        break;
                    }
                    if next == ESC {
                        index += 1;
                        break;
                    }
                }
            } else {
                index += 1;
            }
        }
        // The screen pads its lines; the padding is not text.
        let mut end = text.len();
        while end > 0 && (text[end - 1] == u16::from(b' ') || text[end - 1] == 0xA0) {
            end -= 1;
        }
        text.truncate(end);
        dim.truncate(end);
        inverse.truncate(end);
        grey.truncate(end);
        StyledLine {
            plain: String::from_utf16_lossy(&text),
            dim,
            inverse,
            grey,
        }
    }

    /// The text from the UTF-16 offset `start` on, no-break spaces as spaces.
    pub fn text(&self, start: i32) -> String {
        let start = usize::try_from(start).unwrap_or(0);
        if start >= text::utf16_len(&self.plain) {
            return String::new();
        }
        self.plain[text::utf16_to_byte(&self.plain, start)..].replace('\u{A0}', " ")
    }

    /// The text from `start` on is dim or grey: a hint, not typed text.
    pub fn is_faint_only(&self, start: i32) -> bool {
        let start = usize::try_from(start).unwrap_or(0);
        let mut saw_faint = false;
        for (index, unit) in self.plain.encode_utf16().enumerate().skip(start) {
            if is_whitespace_unit(unit) {
                continue;
            }
            if !(flag(&self.dim, index) || flag(&self.grey, index)) {
                return false;
            }
            saw_faint = true;
        }
        saw_faint
    }

    /// The text from `start` on is dim, but for the cursor on its first
    /// character.
    pub fn is_dim_only(&self, start: i32) -> bool {
        let start = usize::try_from(start).unwrap_or(0);
        let mut saw_dim = false;
        for (index, unit) in self.plain.encode_utf16().enumerate().skip(start) {
            if is_whitespace_unit(unit) {
                continue;
            }
            if flag(&self.dim, index) {
                saw_dim = true;
            } else if !(index == start && flag(&self.inverse, index)) {
                return false;
            }
        }
        saw_dim
    }
}

const ESC: u16 = 0x1B;

/// How many codes a colour's form takes after it: `5;n` or `2;r;g;b`.
fn colour_length(form: i32) -> usize {
    match form {
        5 => 2,
        2 => 4,
        _ => 0,
    }
}

fn flag(flags: &[bool], index: usize) -> bool {
    flags.get(index).copied().unwrap_or(false)
}
