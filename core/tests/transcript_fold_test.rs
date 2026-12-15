// The samples in spec/fold/cases.json, of a folded run of tool calls in one
// line and of the run under way.

use SessionTranscriptEntryKind as Kind;
use muxview_core::prelude::*;

fn cases() -> Json {
    let path = format!("{}/../spec/fold/cases.json", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(path).expect("spec/fold is next to core/");
    Json::parse(&text).expect("cases.json parses")
}

/// An entry kind as spec/transcripts/cases.json writes it.
fn kind(name: &str) -> Kind {
    match name {
        "user" => Kind::User,
        "assistant" => Kind::Assistant,
        "thinking" => Kind::Thinking,
        "note" => Kind::Note,
        "result" => Kind::ToolResult { failed: false },
        "failed result" => Kind::ToolResult { failed: true },
        "compacted" => Kind::Compacted { automatic: false },
        "compacted (auto)" => Kind::Compacted { automatic: true },
        "turn" => Kind::Turn { at_millis: None },
        _ => Kind::Tool {
            name: name
                .strip_prefix("tool:")
                .unwrap_or_else(|| panic!("an entry kind: {name}"))
                .to_string(),
        },
    }
}

/// Entries as the cases write them: kind, text, and a call's id.
fn entries(value: Option<&Json>) -> Vec<SessionTranscriptEntry> {
    value
        .expect("entries")
        .as_array()
        .unwrap_or_default()
        .iter()
        .map(|row| {
            let row = row.as_array().unwrap_or_default();
            let mut entry = SessionTranscriptEntry::new(kind(&row[0].text()), row[1].text());
            entry.call = row.get(2).map(Json::text);
            entry
        })
        .collect()
}

fn agent(name: &str) -> SessionTranscriptAgent {
    match name {
        "claudeCode" => SessionTranscriptAgent::ClaudeCode,
        "codex" => SessionTranscriptAgent::Codex,
        "grok" => SessionTranscriptAgent::Grok,
        "antigravity" => SessionTranscriptAgent::Antigravity,
        _ => panic!("an agent: {name}"),
    }
}

/// Each run reads as its sample says.
#[test]
fn shared_summaries() {
    let cases = cases();
    let samples = cases
        .get("summaries")
        .expect("summaries")
        .as_array()
        .unwrap_or_default();
    assert!(!samples.is_empty());
    for sample in samples {
        let name = sample.get("name").expect("name").text();
        let run = entries(sample.get("entries"));
        let agent = agent(&sample.get("agent").expect("agent").text());
        let running = sample
            .get("running")
            .expect("running")
            .as_bool()
            .unwrap_or_default();
        let expected = sample.get("summary").expect("summary").text();
        assert_eq!(
            expected,
            TranscriptFold::summary(&run, agent, running),
            "{name}"
        );
    }
}

/// The run under way is the one each sample names.
#[test]
fn shared_runs_under_way() {
    let cases = cases();
    let samples = cases
        .get("underWay")
        .expect("underWay")
        .as_array()
        .unwrap_or_default();
    assert!(!samples.is_empty());
    for sample in samples {
        let name = sample.get("name").expect("name").text();
        let entries = entries(sample.get("entries"));
        let open_calls: IndexSet<String> = sample
            .get("openCalls")
            .expect("openCalls")
            .as_array()
            .unwrap_or_default()
            .iter()
            .map(Json::text)
            .collect();
        let working = sample
            .get("working")
            .expect("working")
            .as_bool()
            .unwrap_or_default();
        let start = sample.get("start").expect("start");
        let expected = if start.is_null() {
            None
        } else {
            Some(start.to_i64().unwrap_or_default() as i32)
        };
        assert_eq!(
            expected,
            TranscriptFold::run_under_way(&entries, &open_calls, working),
            "{name}"
        );
    }
}

/// The failures show beside the line, not in it; the Feishu bridge adds them
/// to its card's line itself.
#[test]
fn a_summary_leaves_failures_to_the_caller() {
    let run = [
        SessionTranscriptEntry::new(
            Kind::Tool {
                name: "Bash".to_string(),
            },
            "make",
        ),
        SessionTranscriptEntry::new(Kind::ToolResult { failed: true }, "error"),
    ];
    assert_eq!(
        "Ran 1 shell command",
        TranscriptFold::summary(&run, SessionTranscriptAgent::ClaudeCode, false)
    );
    assert_eq!(1, TranscriptFold::failed_count(&run));
}
