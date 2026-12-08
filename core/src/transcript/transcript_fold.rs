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

    /// "Bash  git status" for one call; "Bash ×2 · Read ×3" for more, in the
    /// order they first ran. Tool names are the agent's own words.
    pub fn summary(run: &[SessionTranscriptEntry]) -> String {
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
