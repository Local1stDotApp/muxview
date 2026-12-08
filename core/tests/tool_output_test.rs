// Port of ToolOutputTest.kt: mirrors `ToolOutputTests` on iOS, with the same
// numbers; the rows must match.

use muxview_core::prelude::*;

fn lines(count: i32) -> String {
    (1..=count)
        .map(|n| format!("line {n}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Kotlin's `substring(start, end)`, in UTF-16 units.
fn substring(text: &str, start: i32, end: i32) -> String {
    let units: Vec<u16> = text.encode_utf16().collect();
    String::from_utf16(&units[start as usize..end as usize]).expect("whole characters")
}

fn span(start: i32, end: i32) -> ToolOutputSpan {
    ToolOutputSpan { start, end }
}

#[test]
fn a_short_output_shows_whole_and_a_long_one_folds() {
    assert!(!ToolOutput::folds("", false));
    assert!(!ToolOutput::folds(&lines(4), false));
    assert!(ToolOutput::folds(&lines(5), false));
    // A failure shows a little more before it folds.
    assert!(!ToolOutput::folds(&lines(6), true));
    assert!(ToolOutput::folds(&lines(7), true));
    // A few long lines would wrap past the preview.
    assert!(ToolOutput::folds(&"word ".repeat(60), false));
    assert_eq!(0, ToolOutput::line_count(""));
    assert_eq!(1, ToolOutput::line_count("one"));
    assert_eq!(2050, ToolOutput::line_count(&lines(2050)));
}

#[test]
fn the_preview_is_the_first_lines_where_places_in_the_whole_output_hold() {
    let text = lines(100);
    let preview = ToolOutput::preview(&text, false);
    assert_eq!(0, preview.start);
    assert_eq!(
        "line 1\nline 2\nline 3\nline 4",
        substring(&text, preview.start, preview.end)
    );
    let failed = ToolOutput::preview(&text, true);
    assert_eq!(
        6,
        substring(&text, failed.start, failed.end)
            .split('\n')
            .count()
    );
    // One line of a megabyte previews only as much as a row holds.
    assert_eq!(
        ToolOutput::PART_LENGTH,
        ToolOutput::preview(&"x".repeat(100_000), false).length()
    );
}

#[test]
fn an_open_output_is_cut_into_rows_at_line_ends_that_together_hold_all_of_it() {
    let text = lines(2050);
    let parts = ToolOutput::parts(&text);
    assert_eq!(
        ((2050 + ToolOutput::PART_LINES - 1) / ToolOutput::PART_LINES) as usize,
        parts.len()
    );
    let at = |i: usize| -> Vec<String> {
        substring(&text, parts[i].start, parts[i].end)
            .split('\n')
            .map(str::to_string)
            .collect()
    };
    assert_eq!("line 1", at(0)[0]);
    assert_eq!(ToolOutput::PART_LINES as usize, at(0).len());
    assert_eq!("line 41", at(1)[0]);
    assert_eq!("line 2050", at(parts.len() - 1).last().unwrap());
    // End to end, with only the line break between two rows left out.
    for pair in parts.windows(2) {
        assert_eq!(pair[0].end + 1, pair[1].start);
    }
    let rebuilt = parts
        .iter()
        .map(|part| substring(&text, part.start, part.end))
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(text, rebuilt);
    for part in &parts {
        assert!(part.length() <= ToolOutput::PART_LENGTH);
    }
}

#[test]
fn a_line_longer_than_a_row_is_cut_between_characters() {
    // Emoji are two UTF-16 units; a row never ends between them.
    let text = format!("head\n{}\ntail", "😀".repeat(3_000));
    let units: Vec<u16> = text.encode_utf16().collect();
    let parts = ToolOutput::parts(&text);
    assert!(parts.len() > 3);
    let mut rebuilt: Vec<u16> = Vec::new();
    let mut at = 0;
    for part in &parts {
        assert!(part.length() <= ToolOutput::PART_LENGTH);
        // Rows follow each other, a line break between two left out.
        assert!(
            part.start == at || (part.start == at + 1 && units[at as usize] == u16::from(b'\n'))
        );
        if part.start > at {
            rebuilt.push(u16::from(b'\n'));
        }
        let last = units[(part.end - 1) as usize];
        assert!(
            !(0xD800..0xDC00).contains(&last),
            "a row ends inside a character"
        );
        rebuilt.extend_from_slice(&units[part.start as usize..part.end as usize]);
        at = part.end;
    }
    assert_eq!(units, rebuilt);
    assert_eq!("head", substring(&text, parts[0].start, parts[0].end));
    assert_eq!(vec![span(0, 0)], ToolOutput::parts(""));
    assert_eq!(vec![span(0, 8)], ToolOutput::parts("one line"));
    // The same rows as on iOS for the same text.
    assert_eq!(
        vec![
            span(0, 4),
            span(5, 2405),
            span(2405, 4805),
            span(4805, 6010)
        ],
        parts
    );
}

#[test]
fn finds_match_shown_is_numbered_in_the_stretch_that_holds_it() {
    let part = span(100, 200);
    let starts = [10, 120, 150, 250];
    assert_eq!(None, ToolOutput::occurrence_in(&part, &starts, 0));
    assert_eq!(Some(0), ToolOutput::occurrence_in(&part, &starts, 1));
    assert_eq!(Some(1), ToolOutput::occurrence_in(&part, &starts, 2));
    assert_eq!(None, ToolOutput::occurrence_in(&part, &starts, 3));
    assert_eq!(None, ToolOutput::occurrence_in(&part, &starts, 9));
}

#[test]
fn a_long_output_folds_under_its_head_and_opens_into_rows() {
    let entry = SessionTranscriptEntry::new;
    let output = entry(
        SessionTranscriptEntryKind::ToolResult { failed: false },
        lines(121),
    );
    let entries = vec![
        entry(SessionTranscriptEntryKind::User, "Read the notes.".into()),
        entry(
            SessionTranscriptEntryKind::Tool {
                name: "Read".into(),
            },
            "notes.txt".into(),
        ),
        output.clone(),
        entry(
            SessionTranscriptEntryKind::Tool {
                name: "Bash".into(),
            },
            "ls".into(),
        ),
        entry(
            SessionTranscriptEntryKind::ToolResult { failed: false },
            "a\nb".into(),
        ),
    ];
    let set = |items: &[i32]| items.iter().copied().collect::<IndexSet<i32>>();
    let text =
        |row: &TranscriptFoldRowOutput| substring(&row.entry.text, row.part.start, row.part.end);
    let folded = TranscriptFold::rows(&entries, &set(&[1]), &set(&[]));
    assert_eq!(
        TranscriptFoldRow::OutputHead {
            index: 2,
            lines: 121,
            failed: false,
            open: false
        },
        folded[3]
    );
    let TranscriptFoldRow::Output(preview) = &folded[4] else {
        panic!("an output row: {:?}", folded[4]);
    };
    assert!(preview.folded && preview.last);
    assert_eq!("line 1\nline 2\nline 3\nline 4", text(preview));
    // A short output stays one row.
    assert_eq!(
        &TranscriptFoldRow::Message {
            index: 4,
            entry: entries[4].clone()
        },
        folded.last().unwrap()
    );

    let open = TranscriptFold::rows(&entries, &set(&[1]), &set(&[2]));
    assert_eq!(
        TranscriptFoldRow::OutputHead {
            index: 2,
            lines: 121,
            failed: false,
            open: true
        },
        open[3]
    );
    let parts: Vec<&TranscriptFoldRowOutput> = open
        .iter()
        .filter_map(|row| match row {
            TranscriptFoldRow::Output(part) => Some(part),
            _ => None,
        })
        .collect();
    assert_eq!(4, parts.len());
    assert_eq!(
        vec![false, false, false, true],
        parts.iter().map(|part| part.last).collect::<Vec<_>>()
    );
    assert_eq!(
        output.text,
        parts
            .iter()
            .map(|part| text(part))
            .collect::<Vec<_>>()
            .join("\n")
    );
    // A closed run hides its outputs, open or not.
    assert_eq!(
        2,
        TranscriptFold::rows(&entries, &set(&[]), &set(&[2])).len()
    );
}
