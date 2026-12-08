// Port of agent/transcript/ToolOutput.kt in android/agent-core/src/main/kotlin/app/local1st/muxview.
// Owner: G1

use crate::prelude::*;

/// How a tool's output shows in an open run of tool calls. A short output
/// shows whole. A longer one folds to its first lines under a toggle that
/// says how many lines it has; open, it shows all of them, in rows of a
/// screenful or so, which a list draws and scrolls fast. Places are UTF-16
/// units, as on iOS, and only "\n" ends a line.
pub struct ToolOutput;

impl ToolOutput {
    /// Past this many characters an output folds even in a few lines: they
    /// would wrap past the preview on a phone.
    pub const PREVIEW_LENGTH: i32 = 200;

    /// A row of an open output holds at most this many lines, and this many
    /// UTF-16 units.
    pub const PART_LINES: i32 = 40;
    pub const PART_LENGTH: i32 = 2_400;

    /// Lines a folded output shows; a failure shows a little more.
    pub fn preview_lines(failed: bool) -> i32 {
        if failed { 6 } else { 4 }
    }

    /// Lines in the output; an empty one has none.
    pub fn line_count(text: &str) -> i32 {
        if text.is_empty() {
            0
        } else {
            text.bytes().filter(|&byte| byte == b'\n').count() as i32 + 1
        }
    }

    /// Whether the output folds behind a toggle, or is short enough to show
    /// whole.
    pub fn folds(text: &str, failed: bool) -> bool {
        kt::utf16_len(text) > Self::PREVIEW_LENGTH as usize
            || Self::line_count(text) > Self::preview_lines(failed)
    }

    /// The folded output's first lines, from the start, so Find's places in
    /// the whole output hold in it too.
    pub fn preview(text: &str, failed: bool) -> ToolOutputSpan {
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut end = 0;
        for _ in 0..Self::preview_lines(failed) {
            if end < units.len() {
                end = line_end(&units, end);
            }
        }
        // Without the line break that ends the last line shown.
        if end > 0 && units[end - 1] == u16::from(b'\n') {
            end -= 1;
        }
        let length = (end as i32).min(Self::PART_LENGTH);
        ToolOutputSpan {
            start: 0,
            end: cut(&units, length, 0),
        }
    }

    /// The open output's rows, end to end. Each ends at a line end where it
    /// can; a line longer than a row is cut between characters, never inside
    /// one.
    pub fn parts(text: &str) -> Vec<ToolOutputSpan> {
        if text.is_empty() {
            return vec![ToolOutputSpan { start: 0, end: 0 }];
        }
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut parts = Vec::new();
        let mut start = 0;
        while start < units.len() {
            let mut end = start;
            let mut lines = 0;
            while end < units.len() && lines < Self::PART_LINES {
                let next = line_end(&units, end);
                if next - start > Self::PART_LENGTH as usize {
                    // A row of lines ends before a line that does not fit; a
                    // line alone is cut.
                    if end == start {
                        end = start + cut(&units, Self::PART_LENGTH, start as i32).max(1) as usize;
                    }
                    break;
                }
                end = next;
                lines += 1;
            }
            // The line break between two rows belongs to neither.
            let shown = if end > start && units[end - 1] == u16::from(b'\n') {
                end - 1
            } else {
                end
            };
            parts.push(ToolOutputSpan {
                start: start as i32,
                end: shown as i32,
            });
            start = end;
        }
        parts
    }

    /// Find's match number `occurrence` in the whole output, as a number
    /// among the matches in `part`, which a row finds in its own text; `None`
    /// when the match is not in it. `starts` are where the matches start in
    /// the whole output.
    pub fn occurrence_in(part: &ToolOutputSpan, starts: &[i32], occurrence: i32) -> Option<i32> {
        let at = *starts.get(usize::try_from(occurrence).ok()?)?;
        if !part.contains(at) {
            return None;
        }
        Some(
            starts
                .iter()
                .filter(|&&start| start >= part.start && start < at)
                .count() as i32,
        )
    }
}

/// Just past the "\n" that ends the line at `start`, or the text's end.
fn line_end(units: &[u16], start: usize) -> usize {
    match units[start..]
        .iter()
        .position(|&unit| unit == u16::from(b'\n'))
    {
        Some(found) => start + found + 1,
        None => units.len(),
    }
}

/// `length` units from `start`, one fewer when that would end between the
/// halves of a character outside the BMP.
fn cut(units: &[u16], length: i32, start: i32) -> i32 {
    let end = start as i64 + length as i64;
    if length <= 0
        || end >= units.len() as i64
        || !(0xD800..0xDC00).contains(&units[(end - 1) as usize])
    {
        return length;
    }
    length - 1
}

/// Where a stretch of the output starts and ends, in UTF-16 units.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ToolOutputSpan {
    pub start: i32,
    pub end: i32,
}

impl ToolOutputSpan {
    pub fn length(&self) -> i32 {
        self.end - self.start
    }

    /// Kotlin's `operator fun contains`: `at` lies in `start until end`.
    pub fn contains(&self, at: i32) -> bool {
        at >= self.start && at < self.end
    }
}
