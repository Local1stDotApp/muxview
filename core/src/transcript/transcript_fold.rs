// Port of agent/transcript/TranscriptFold.kt in android/agent-core/src/main/kotlin/app/local1st/muxview.
// Owner: G2

use crate::prelude::*;

/// A transcript's rows with each run of tool calls and their results folded
/// into one line, as Claude Code folds them; a tap opens a run, or the
/// summary a compaction left.
pub struct TranscriptFold;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TranscriptFoldRow {
    /// A message, or a call or result of an open run; `index` in the entries.
    Message {
        index: i32,
        entry: SessionTranscriptEntry,
    },
    /// A run of tool calls between two messages; `start` stays put as the log
    /// grows.
    Tools {
        start: i32,
        entries: Vec<SessionTranscriptEntry>,
        expanded: bool,
    },
    /// Where the conversation was compacted; a tap shows the `summary` that
    /// replaced what is above it, in the row after it.
    Compaction {
        index: i32,
        automatic: bool,
        summary: String,
        expanded: bool,
    },
    Summary {
        index: i32,
        text: String,
    },
    /// A long tool output's first row: how many lines it has; a tap opens it
    /// in full or folds it again.
    OutputHead {
        index: i32,
        lines: i32,
        failed: bool,
        open: bool,
    },
    Output(TranscriptFoldRowOutput),
}

/// Of a long tool output, its first lines while `folded`, or one stretch of
/// it while open; `last` ends the block its rows make. A struct of its own:
/// tests pick these rows out of a list.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TranscriptFoldRowOutput {
    pub index: i32,
    pub entry: SessionTranscriptEntry,
    pub part: ToolOutputSpan,
    pub folded: bool,
    pub last: bool,
}

impl TranscriptFoldRowOutput {
    pub fn failed(&self) -> bool {
        matches!(
            self.entry.kind,
            SessionTranscriptEntryKind::ToolResult { failed: true }
        )
    }

    /// The stretch of the output this row shows; its span counts UTF-16
    /// units, as Kotlin's `substring` does.
    pub fn text(&self) -> String {
        let text = &self.entry.text;
        let from = kt::utf16_to_byte(text, usize::try_from(self.part.start).unwrap_or(0));
        let to = kt::utf16_to_byte(text, usize::try_from(self.part.end).unwrap_or(0));
        text.get(from..to.max(from)).unwrap_or_default().to_string()
    }
}

impl TranscriptFold {
    /// The rows of `entries`: the runs whose first index is in `expanded`
    /// open, and the long outputs whose index is in `open_outputs` (empty in
    /// Kotlin's default) open in full.
    pub fn rows(
        entries: &[SessionTranscriptEntry],
        expanded: &IndexSet<i32>,
        open_outputs: &IndexSet<i32>,
    ) -> Vec<TranscriptFoldRow> {
        let mut rows = Vec::new();
        let mut index = 0;
        while index < entries.len() {
            let at = index as i32;
            if let SessionTranscriptEntryKind::Compacted { automatic } = entries[index].kind {
                let summary = &entries[index].text;
                let open = expanded.contains(&at) && !summary.is_empty();
                rows.push(TranscriptFoldRow::Compaction {
                    index: at,
                    automatic,
                    summary: summary.clone(),
                    expanded: open,
                });
                if open {
                    rows.push(TranscriptFoldRow::Summary {
                        index: at,
                        text: summary.clone(),
                    });
                }
                index += 1;
                continue;
            }
            if !Self::is_tool(&entries[index]) {
                rows.push(TranscriptFoldRow::Message {
                    index: at,
                    entry: entries[index].clone(),
                });
                index += 1;
                continue;
            }
            let mut end = index;
            while end < entries.len() && Self::is_tool(&entries[end]) {
                end += 1;
            }
            let run = &entries[index..end];
            let open = expanded.contains(&at);
            rows.push(TranscriptFoldRow::Tools {
                start: at,
                entries: run.to_vec(),
                expanded: open,
            });
            if open {
                for (offset, entry) in run.iter().enumerate() {
                    rows.extend(Self::entry_rows(
                        entry,
                        (index + offset) as i32,
                        open_outputs,
                    ));
                }
            }
            index = end;
        }
        rows
    }

    /// A call or a short output in one row. A long output folds to its first
    /// lines under a row that says how long it is; open, it runs over rows of
    /// a screenful or so, as one block.
    fn entry_rows(
        entry: &SessionTranscriptEntry,
        index: i32,
        open_outputs: &IndexSet<i32>,
    ) -> Vec<TranscriptFoldRow> {
        let message = || TranscriptFoldRow::Message {
            index,
            entry: entry.clone(),
        };
        let SessionTranscriptEntryKind::ToolResult { failed } = entry.kind else {
            return vec![message()];
        };
        if !ToolOutput::folds(&entry.text, failed) {
            return vec![message()];
        }
        let open = open_outputs.contains(&index);
        let head = TranscriptFoldRow::OutputHead {
            index,
            lines: ToolOutput::line_count(&entry.text),
            failed,
            open,
        };
        if !open {
            let part = ToolOutput::preview(&entry.text, failed);
            return vec![
                head,
                TranscriptFoldRow::Output(TranscriptFoldRowOutput {
                    index,
                    entry: entry.clone(),
                    part,
                    folded: true,
                    last: true,
                }),
            ];
        }
        let parts = ToolOutput::parts(&entry.text);
        let count = parts.len();
        let mut rows = vec![head];
        rows.extend(parts.into_iter().enumerate().map(|(at, part)| {
            TranscriptFoldRow::Output(TranscriptFoldRowOutput {
                index,
                entry: entry.clone(),
                part,
                folded: false,
                last: at + 1 == count,
            })
        }));
        rows
    }

    /// A folded run of tool calls in one line, in the words of the agent's
    /// own screen. Claude Code's main view folds a run as "Read 3 files, ran
    /// 2 shell commands" (2.1.327), and words it as under way while
    /// `running` ("Running 1 shell command…"). The other agents' screens
    /// fold nothing: they head each call on a line of its own
    /// (`SessionTranscript::step_headings`), so their runs are summed up in
    /// their own tool names, "Ran  git status" for one call and "Ran ×2 ·
    /// read_file" for more, whether running or not. Claude Code's words
    /// would count those names only as "called 3 tools".
    pub fn summary(
        run: &[SessionTranscriptEntry],
        agent: SessionTranscriptAgent,
        running: bool,
    ) -> String {
        match agent {
            SessionTranscriptAgent::ClaudeCode => Self::claude_code_summary(run, running),
            SessionTranscriptAgent::Codex
            | SessionTranscriptAgent::Grok
            | SessionTranscriptAgent::Antigravity => Self::tally(run),
        }
    }

    /// Where the run of tool calls under way starts in `entries`: the run
    /// the conversation ends in, while the agent is `working` and a call of
    /// that run has no result yet. Claude Code writes most calls with their
    /// result, as they end (2.1.333), and some as they start (2.1.334); a
    /// call without its result is one whose id the transcript's
    /// `open_calls` still holds. Calls made together end in any order, so
    /// any of them counts. A call the log gave no id is under way while it
    /// ends the run.
    pub fn run_under_way(
        entries: &[SessionTranscriptEntry],
        open_calls: &IndexSet<String>,
        working: bool,
    ) -> Option<i32> {
        let end = entries.len();
        if !working || !entries.last().is_some_and(Self::is_tool) {
            return None;
        }
        let start = entries
            .iter()
            .rposition(|entry| !Self::is_tool(entry))
            .map_or(0, |before| before + 1);
        let out = entries[start..].iter().enumerate().any(|(offset, entry)| {
            let SessionTranscriptEntryKind::Tool { .. } = entry.kind else {
                return false;
            };
            match &entry.call {
                Some(id) => open_calls.contains(id),
                None => start + offset + 1 == end,
            }
        });
        out.then_some(start as i32)
    }

    /// A Claude Code run as its main view folds it (2.1.327): what the calls
    /// did, in Claude Code's order, the first part capitalised and the
    /// rest joined by commas ("Edited 2 files +5 -1, read 1 file, ran 2
    /// shell commands"). Edits count the files changed and the lines added
    /// and removed, a tool server goes by its name ("called tracker 2
    /// times"), a lone agent by its description. While `running` the verbs
    /// are the ones for work under way and the line ends in "…". Its
    /// detailed view (ctrl+o) shows the calls themselves.
    fn claude_code_summary(run: &[SessionTranscriptEntry], running: bool) -> String {
        let verb = |done: &'static str, doing: &'static str| if running { doing } else { done };
        let count = |n: usize, noun: &str, nouns: &str| {
            format!("{n} {}", if n == 1 { noun } else { nouns })
        };
        let calls: Vec<(&str, &str)> = run
            .iter()
            .filter_map(|entry| match &entry.kind {
                SessionTranscriptEntryKind::Tool { name } => {
                    Some((name.as_str(), entry.text.as_str()))
                }
                _ => None,
            })
            .collect();
        if calls.is_empty() {
            return "…".to_string();
        }
        let of = |names: &[&str]| {
            calls
                .iter()
                .filter(|(name, _)| names.contains(name))
                .count()
        };
        let mut parts: Vec<String> = Vec::new();

        // Edits: the files changed, and the lines added and removed.
        let edited: IndexSet<&str> = calls
            .iter()
            .filter(|(name, _)| Self::EDIT_TOOLS.contains(name))
            .map(|(_, input)| first_line(input))
            .collect();
        if !edited.is_empty() {
            let (added, removed) = Self::changed_lines(run);
            let mut part = format!(
                "{} {}",
                verb("edited", "editing"),
                count(edited.len(), "file", "files")
            );
            if added > 0 {
                part.push_str(&format!(" +{added}"));
            }
            if removed > 0 {
                part.push_str(&format!(" -{removed}"));
            }
            parts.push(part);
        }
        let searches = of(Self::SEARCH_TOOLS);
        if searches > 0 {
            parts.push(format!(
                "{} {}",
                verb("searched for", "searching for"),
                count(searches, "pattern", "patterns")
            ));
        }
        let reads = of(&["Read"]);
        if reads > 0 {
            parts.push(format!(
                "{} {}",
                verb("read", "reading"),
                count(reads, "file", "files")
            ));
        }
        let lists = of(&["LS"]);
        if lists > 0 {
            parts.push(format!(
                "{} {}",
                verb("listed", "listing"),
                count(lists, "directory", "directories")
            ));
        }
        // Tool servers, by name: "called tracker 2 times".
        let servers: Vec<&str> = calls
            .iter()
            .filter_map(|(name, _)| name.strip_prefix("mcp__"))
            .map(|rest| rest.split("__").next().unwrap_or(rest))
            .collect();
        if !servers.is_empty() {
            let named: IndexSet<&str> = servers.iter().copied().collect();
            let mut part = format!(
                "{} {}",
                verb("called", "calling"),
                named.into_iter().collect::<Vec<_>>().join(", ")
            );
            if servers.len() > 1 {
                part.push_str(&format!(" {}", count(servers.len(), "time", "times")));
            }
            parts.push(part);
        }
        let agents: Vec<&str> = calls
            .iter()
            .filter(|(name, _)| Self::AGENT_TOOLS.contains(name))
            .map(|(_, input)| first_line(input))
            .collect();
        match agents.as_slice() {
            [] => {}
            [description] if !description.is_empty() => {
                parts.push(format!("{} agent · {description}", verb("ran", "running")));
            }
            _ => parts.push(format!(
                "{} {}",
                verb("ran", "running"),
                count(agents.len(), "agent", "agents")
            )),
        }
        let other = calls
            .iter()
            .filter(|(name, _)| !Self::NAMED_TOOLS.contains(name) && !name.starts_with("mcp__"))
            .count();
        if other > 0 {
            parts.push(format!(
                "{} {}",
                verb("called", "calling"),
                count(other, "tool", "tools")
            ));
        }
        let shell = of(&["Bash"]);
        if shell > 0 {
            parts.push(format!(
                "{} {}",
                verb("ran", "running"),
                count(shell, "shell command", "shell commands")
            ));
        }
        let joined = parts.join(", ");
        let mut chars = joined.chars();
        let mut summary: String = chars
            .next()
            .map(|first| first.to_ascii_uppercase())
            .into_iter()
            .collect();
        summary.push_str(chars.as_str());
        if running {
            summary.push('…');
        }
        summary
    }

    /// Edits, counted by the files they changed.
    const EDIT_TOOLS: &[&str] = &["Edit", "MultiEdit", "Write", "NotebookEdit"];
    /// Searches, counted as patterns.
    const SEARCH_TOOLS: &[&str] = &["Grep", "Glob"];
    /// Agents, named by their description when there is one.
    const AGENT_TOOLS: &[&str] = &["Task", "Agent"];
    /// The tools Claude Code's line names by what they did; a call to any
    /// other, but for a tool server's, counts as one of "called N tools".
    const NAMED_TOOLS: &[&str] = &[
        "Edit",
        "MultiEdit",
        "Write",
        "NotebookEdit",
        "Grep",
        "Glob",
        "Read",
        "LS",
        "Task",
        "Agent",
        "Bash",
    ];

    /// The lines a run's edits added and removed, from what their results
    /// say first ("Added 2 lines, removed 1 line", "Wrote 3 lines to …").
    /// Only a count of lines counts: a shell command's output ("added 3
    /// packages, removed 1 package") says nothing of the edits.
    fn changed_lines(run: &[SessionTranscriptEntry]) -> (usize, usize) {
        let mut added = 0;
        let mut removed = 0;
        for entry in run {
            if entry.kind != (SessionTranscriptEntryKind::ToolResult { failed: false }) {
                continue;
            }
            let parts: Vec<&str> = first_line(&entry.text).split(", ").collect();
            let count = |word: &str| -> usize {
                parts
                    .iter()
                    .find_map(|part| part.strip_prefix(word))
                    .map_or(0, line_count)
            };
            added += count("Added ") + count("Wrote ");
            removed += count("removed ") + count("Removed ");
        }
        (added, removed)
    }

    /// A run in the agent's own tool names, for the agents whose screens
    /// head each step: "Ran  git status" for one call; "Ran ×2 · read_file"
    /// for more, in the order they first ran.
    fn tally(run: &[SessionTranscriptEntry]) -> String {
        let mut counts: IndexMap<&str, i32> = IndexMap::new();
        let mut only = "";
        for entry in run {
            let SessionTranscriptEntryKind::Tool { name } = &entry.kind else {
                continue;
            };
            *counts.entry(name.as_str()).or_insert(0) += 1;
            only = &entry.text;
        }
        if counts.is_empty() {
            return "…".to_string();
        }
        if counts.len() == 1
            && let Some((name, &1)) = counts.first()
        {
            return if only.is_empty() {
                name.to_string()
            } else {
                format!("{name}  {}", SessionTranscriptScanner::one_line(only))
            };
        }
        counts
            .iter()
            .map(|(name, count)| {
                if *count > 1 {
                    format!("{name} ×{count}")
                } else {
                    name.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join(" · ")
    }

    /// Results in the run that failed; a failure shows while the run is
    /// folded.
    pub fn failed_count(run: &[SessionTranscriptEntry]) -> i32 {
        run.iter()
            .filter(|entry| {
                matches!(
                    entry.kind,
                    SessionTranscriptEntryKind::ToolResult { failed: true }
                )
            })
            .count() as i32
    }

    fn is_tool(entry: &SessionTranscriptEntry) -> bool {
        matches!(
            entry.kind,
            SessionTranscriptEntryKind::Tool { .. } | SessionTranscriptEntryKind::ToolResult { .. }
        )
    }
}

/// The text before its first line feed, without a carriage return before
/// that: a path, an agent's description, a result's first line.
fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or("")
}

/// The number of lines in what follows "Added " ("2 lines"), or 0 when
/// what follows is not a count of lines.
fn line_count(rest: &str) -> usize {
    let mut words = rest.split(' ');
    let (Some(number), Some("line" | "lines")) = (words.next(), words.next()) else {
        return 0;
    };
    if number.is_empty() || number.len() > 9 || !number.bytes().all(|b| b.is_ascii_digit()) {
        return 0;
    }
    number.parse().unwrap_or(0)
}
