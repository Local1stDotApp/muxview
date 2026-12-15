// Transcript search, with the samples in spec/find/cases.json, which iOS and
// the web page run too.

use muxview_core::*;

fn entry(kind: SessionTranscriptEntryKind, text: &str) -> SessionTranscriptEntry {
    SessionTranscriptEntry::new(kind, text)
}

fn tool(name: &str) -> SessionTranscriptEntryKind {
    SessionTranscriptEntryKind::Tool { name: name.into() }
}

fn transcript() -> SessionTranscript {
    SessionTranscript::new(
        SessionTranscriptAgent::ClaudeCode,
        Some("Fix the Crash".into()),
        vec![
            entry(
                SessionTranscriptEntryKind::User,
                "Why does the app crash on launch?",
            ),
            entry(tool("Bash"), "grep -rn crash Sources"),
            entry(
                SessionTranscriptEntryKind::ToolResult { failed: false },
                "Sources/App.swift:12: // crash here, CRASH there",
            ),
            entry(
                SessionTranscriptEntryKind::Assistant,
                "The **crash** comes from a force unwrap.",
            ),
            entry(
                SessionTranscriptEntryKind::Compacted { automatic: true },
                "Summary: we fixed the crash.",
            ),
            entry(SessionTranscriptEntryKind::User, "Thanks"),
        ],
    )
}

fn at(index: i32) -> TranscriptSearchPlace {
    TranscriptSearchPlace::Entry { index }
}

#[test]
fn finds_every_place_in_reading_order() {
    let matches = TranscriptSearch::matches("crash", &transcript(), &["Any other crash?".into()]);
    assert_eq!(
        matches
            .iter()
            .map(|found| found.place.clone())
            .collect::<Vec<_>>(),
        vec![
            TranscriptSearchPlace::Title,
            at(0),
            at(1),
            at(2),
            at(2),
            at(3),
            at(4),
            TranscriptSearchPlace::Outgoing { index: 0 },
        ]
    );
    assert_eq!(
        matches
            .iter()
            .filter(|found| found.place == at(2))
            .map(|found| found.occurrence)
            .collect::<Vec<_>>(),
        vec![0, 1]
    );
}

#[test]
fn ignores_case_accents_and_width() {
    assert_eq!(TranscriptSearch::count("CAFE", "café, Café, ｃａｆｅ"), 3);
    assert_eq!(
        TranscriptSearch::count("Café", "cafe CAFÉ"),
        2,
        "an accented query finds the plain word"
    );
    assert_eq!(
        TranscriptSearch::count("cafe", "cafe\u{301}"),
        1,
        "a decomposed accent"
    );
    assert_eq!(
        TranscriptSearch::count("  bash ", "Bash  ls"),
        1,
        "the query is trimmed"
    );
    assert!(TranscriptSearch::matches("   ", &transcript(), &[]).is_empty());
}

#[test]
fn tool_calls_are_searched_by_name_and_argument() {
    assert_eq!(
        TranscriptSearch::matches("bash", &transcript(), &[])
            .into_iter()
            .map(|found| found.place)
            .collect::<Vec<_>>(),
        vec![at(1)]
    );
    assert_eq!(TranscriptSearch::text(&entry(tool("Read"), "")), "Read");
}

#[test]
fn starts_near_what_is_on_screen_and_wraps() {
    let matches = TranscriptSearch::matches("crash", &transcript(), &[]);
    assert_eq!(
        TranscriptSearch::start_index(&matches, None),
        Some(matches.len() as i32 - 1),
        "at the end: the newest"
    );
    assert_eq!(
        TranscriptSearch::start_index(&matches, Some(&at(2))),
        Some(4),
        "the last match at or before the place"
    );
    assert_eq!(
        TranscriptSearch::start_index(&matches, Some(&TranscriptSearchPlace::Title)),
        Some(0)
    );
    assert_eq!(TranscriptSearch::start_index(&[], None), None);
    assert_eq!(TranscriptSearch::step(0, -1, 5), 4);
    assert_eq!(TranscriptSearch::step(4, 1, 5), 0);
}

#[test]
fn ranges_for_highlighting() {
    let ranges = TranscriptSearch::ranges("ab", "abab xAB");
    assert_eq!(
        ranges.iter().map(|range| range.start).collect::<Vec<_>>(),
        vec![0, 2, 6]
    );
    // The range's last unit.
    assert_eq!(
        ranges.iter().map(|range| range.end - 1).collect::<Vec<_>>(),
        vec![1, 3, 7]
    );
    // A full-width match covers the original characters.
    assert_eq!(TranscriptSearch::ranges("cafe", "ｃａｆｅ!"), vec![0..4]);
    // A character outside the basic plane keeps its place.
    assert_eq!(TranscriptSearch::ranges("cat", "😀 cat"), vec![3..6]);
}

/// `this[key]!!`.
fn member<'a>(value: &'a Json, key: &str) -> &'a Json {
    value
        .get(key)
        .unwrap_or_else(|| panic!("the sample has no {key}"))
}

#[test]
fn shared_samples() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../spec/find/cases.json");
    let text = std::fs::read_to_string(path).expect("spec/find is next to core/");
    let spec = Json::parse(&text).expect("cases.json parses");
    for sample in member(&spec, "cases").as_array().unwrap_or_default() {
        let name = member(sample, "name").text();
        let needle = member(sample, "needle").text();
        let text = member(sample, "text").text();
        let ranges: Vec<std::ops::Range<i32>> = member(sample, "ranges")
            .as_array()
            .unwrap_or_default()
            .iter()
            .map(|pair| {
                pair.as_array().unwrap_or_default()[0]
                    .to_i64()
                    .unwrap_or_default() as i32
                    ..pair.as_array().unwrap_or_default()[1]
                        .to_i64()
                        .unwrap_or_default() as i32
            })
            .collect();
        assert_eq!(TranscriptSearch::ranges(&needle, &text), ranges, "{name}");
        assert_eq!(
            TranscriptSearch::count(&needle, &text),
            ranges.len() as i32,
            "{name}"
        );
        assert_eq!(
            TranscriptSearch::matches_in(&needle, Some(&text), &[], &[]).len(),
            ranges.len(),
            "{name}"
        );
    }
}
