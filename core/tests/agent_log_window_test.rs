// The server's side is `AgentLogRange::script`, checked by hand on BSD, GNU
// and BusyBox tools; `FakeServer` does what it does, without the filtering.

mod temp_dir;

use muxview_core::prelude::*;
use std::cell::{Cell, RefCell};
use std::io::Write;
use std::ops::RangeInclusive;
use std::process::Command;
use temp_dir::TempDir;

/// Files by path, as the server has them.
#[derive(Default)]
struct FakeServer {
    files: RefCell<HashMap<String, Vec<u8>>>,
    calls: RefCell<Vec<(String, String, String)>>,
    finds: Cell<i32>,
    /// The read (counted from 1) that fails, as a dropped connection would.
    failing: Cell<Option<usize>>,
}

fn removing<'a>(text: &'a str, prefix: &str, suffix: &str) -> &'a str {
    let text = text.strip_prefix(prefix).unwrap_or(text);
    text.strip_suffix(suffix).unwrap_or(text)
}

impl AgentLogReaderRunner for FakeServer {
    fn run(&self, lines: &[String]) -> Result<Vec<u8>> {
        if lines[0].contains("XFQ=") {
            return Ok(self.find(lines));
        }
        // The first line names the file and the stretch: f='…'; s=…; e=…
        let fields: Vec<&str> = lines[0].split("; ").collect();
        let path = removing(fields[0], "f='", "'").to_string();
        let start_text = removing(fields[1], "s=", "").to_string();
        let end_text = removing(fields[2], "e=", "").to_string();
        self.calls
            .borrow_mut()
            .push((path.clone(), start_text.clone(), end_text.clone()));
        if Some(self.calls.borrow().len()) == self.failing.get() {
            return Err(AgentError::io("Connection lost"));
        }
        let files = self.files.borrow();
        let Some(bytes) = files.get(&path) else {
            return Ok(b"xf-missing\n".to_vec());
        };
        let size = bytes.len() as i64;
        let mut e = if end_text == "end" {
            size
        } else {
            end_text.parse::<i64>().expect("an end").min(size)
        };
        e = e.max(0);
        let mut s = start_text.parse::<i64>().expect("a start");
        if s < 0 {
            s = (e + s).max(0);
        }
        if s > e {
            s = e;
        }
        let s0 = if s > 0 { s - 1 } else { 0 };
        let n = e - s0;
        let raw = &bytes[s0 as usize..e as usize];
        let mut skip = 0i64;
        if s > 0 && n > 0 {
            skip = match raw.iter().position(|&b| b == b'\n') {
                Some(at) => at as i64 + 1,
                None => n,
            };
        }
        let mut drop = 0i64;
        if n > 0 && raw.last() != Some(&b'\n') {
            drop = match raw.iter().rposition(|&b| b == b'\n') {
                Some(at) => n - at as i64 - 1,
                None => n,
            };
        }
        let keep = (n - skip - drop).max(0);
        let mut out = format!("xf-range {} {} {size}\n", s0 + skip, s0 + skip + keep).into_bytes();
        if keep > 0 {
            out.extend_from_slice(&raw[skip as usize..(skip + keep) as usize]);
        }
        Ok(out)
    }
}

impl FakeServer {
    /// `AgentLogRange::find_script`: the newest line before the end that
    /// holds the text, as awk counts it.
    fn find(&self, lines: &[String]) -> Vec<u8> {
        self.finds.set(self.finds.get() + 1);
        let first: Vec<&str> = lines[0].split("; ").collect();
        let path = removing(first[0], "f='", "'");
        let query = removing(first[1], "XFQ='", "'");
        let fold = lines[1].contains("-v fold=1");
        let end: usize = lines[1]
            .split("head -c ")
            .nth(1)
            .expect("head -c")
            .split(' ')
            .next()
            .expect("a count")
            .parse()
            .expect("a number");
        let files = self.files.borrow();
        let Some(data) = files.get(path) else {
            return b"xf-none\n".to_vec();
        };
        let mut position = 0;
        let mut at: Option<usize> = None;
        for line in data[..end.min(data.len())].split(|&b| b == b'\n') {
            let line = String::from_utf8_lossy(line);
            let (haystack, needle) = if fold {
                (line.to_lowercase(), query.to_lowercase())
            } else {
                (line.to_string(), query.to_string())
            };
            if haystack.contains(&needle) && !line.starts_with(r#"{"type":"api-request"#) {
                at = Some(position);
            }
            position += line.len() + 1;
        }
        match at {
            Some(at) => format!("xf-at {at}").into_bytes(),
            None => b"xf-none".to_vec(),
        }
    }

    fn put(&self, path: &str, text: &str) {
        self.files
            .borrow_mut()
            .insert(path.to_string(), text.as_bytes().to_vec());
    }

    fn append(&self, path: &str, text: &str) {
        self.files
            .borrow_mut()
            .get_mut(path)
            .expect("the file")
            .extend_from_slice(text.as_bytes());
    }

    fn calls(&self) -> Vec<(String, String, String)> {
        self.calls.borrow().clone()
    }
}

fn user(text: &str) -> String {
    format!(r#"{{"type":"user","message":{{"role":"user","content":"{text}"}}}}"#)
}

fn assistant(text: &str) -> String {
    format!(
        r#"{{"type":"assistant","message":{{"role":"assistant","content":[{{"type":"text","text":"{text}"}}]}}}}"#
    )
}

fn log(turns: RangeInclusive<i32>) -> String {
    turns
        .map(|i| {
            format!(
                "{}\n{}\n",
                user(&format!("question {i}")),
                assistant(&format!("answer {i}"))
            )
        })
        .collect()
}

/// A run of tool calls with nothing said, as a research run writes it: a
/// thought, a call and its output, `count` times.
fn tool_run(count: i32, output: usize) -> String {
    (0..count)
        .map(|i| {
            format!(
                r#"{{"type":"assistant","message":{{"role":"assistant","content":[{{"type":"thinking","thinking":"Step {i}: read the next source","signature":"s"}}]}}}}"#
            ) + "\n"
                + &format!(
                    r#"{{"type":"assistant","message":{{"role":"assistant","content":[{{"type":"tool_use","id":"t{i}","name":"Bash","input":{{"command":"fetch source {i}"}}}}]}}}}"#
                )
                + "\n"
                + &format!(
                    r#"{{"type":"user","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"t{i}","content":"{}"}}]}}}}"#,
                    "x".repeat(output)
                )
                + "\n"
        })
        .collect()
}

/// Lines Claude Code writes for itself, which show nothing.
fn bookkeeping(count: i32) -> String {
    (0..count)
        .map(|i| {
            format!(
                r#"{{"type":"data-flow-records","records":[{i}],"pad":"{}"}}"#,
                "p".repeat(80)
            ) + "\n"
        })
        .collect()
}

fn texts(transcript: Option<&SessionTranscript>) -> Vec<String> {
    transcript.map_or_else(Vec::new, |transcript| {
        transcript
            .entries
            .iter()
            .map(|entry| entry.text.clone())
            .collect()
    })
}

fn transcript(outcome: Result<AgentLogReaderOutcome>) -> SessionTranscript {
    match outcome {
        Ok(AgentLogReaderOutcome::Read {
            transcript: Some(transcript),
            ..
        }) => transcript,
        Ok(AgentLogReaderOutcome::Read { .. }) => panic!("no conversation"),
        other => panic!("nothing read: {other:?}"),
    }
}

fn parts(paths: &[&str]) -> Vec<String> {
    paths.iter().map(|path| path.to_string()).collect()
}

fn last_n(texts: &[String], n: usize) -> Vec<String> {
    texts[texts.len().saturating_sub(n)..].to_vec()
}

#[test]
fn the_first_read_takes_only_the_end_and_earlier_stretches_join_up_exactly() {
    let server = FakeServer::default();
    let full = log(0..=199);
    server.put("/l.jsonl", &full);
    let reader = AgentLogReader::new(1000, 3000);
    let first = transcript(reader.read_more(&parts(&["/l.jsonl"]), &server));
    assert_eq!(server.calls()[0].1, "-1000");
    assert!(first.entries.len() < 20);
    assert_eq!(
        texts(Some(&first)).last().map(String::as_str),
        Some("answer 199")
    );
    assert!(reader.has_earlier());

    let mut last = first;
    let mut pages = 0;
    while let Some(earlier) = reader.read_earlier(&server).expect("a read") {
        let before = last.entries.len() as i32;
        last = earlier.transcript.expect("a transcript");
        assert_eq!(earlier.entries, last.entries.len() as i32 - before);
        assert!(earlier.user_messages <= earlier.entries);
        pages += 1;
        assert!(pages < 100);
    }
    assert!(!reader.has_earlier());
    assert_eq!(SessionTranscript::parse(&full), Some(last.clone()));
    assert_eq!(
        texts(Some(&last)).first().map(String::as_str),
        Some("question 0")
    );
}

/// A research session: compacted, then ten minutes of tool calls with
/// nothing said. Its last megabyte held no message, and the screen said
/// nothing was recorded yet.
#[test]
fn a_long_run_of_tool_calls_at_the_end_shows_as_it_is() {
    let server = FakeServer::default();
    let full = log(0..=2) + &user("research the harness") + "\n" + &tool_run(40, 400);
    server.put("/l.jsonl", &full);
    let reader = AgentLogReader::new(4000, 8000);
    let first = transcript(reader.read_more(&parts(&["/l.jsonl"]), &server));
    assert_eq!(server.calls().len(), 1, "what the end shows, at once");
    assert!(!first.entries.iter().any(|entry| {
        entry.kind == SessionTranscriptEntryKind::User
            || entry.kind == SessionTranscriptEntryKind::Assistant
    }));
    assert_eq!(
        first.entries.last(),
        Some(&SessionTranscriptEntry::new(
            SessionTranscriptEntryKind::ToolResult { failed: false },
            "x".repeat(400)
        ))
    );
    assert!(first.entries.contains(&SessionTranscriptEntry::new(
        SessionTranscriptEntryKind::Tool {
            name: "Bash".into()
        },
        "fetch source 39"
    )));
    assert!(first.entries.contains(&SessionTranscriptEntry::new(
        SessionTranscriptEntryKind::Thinking,
        "Step 39: read the next source"
    )));
    assert!(reader.has_earlier());

    let mut last = first;
    while let Some(earlier) = reader.read_earlier(&server).expect("a read") {
        match earlier.transcript {
            Some(transcript) => last = transcript,
            None => break,
        }
    }
    assert_eq!(SessionTranscript::parse(&full), Some(last));
}

#[test]
fn an_end_that_shows_nothing_reads_back_until_something_does() {
    let server = FakeServer::default();
    server.put("/l.jsonl", &(log(0..=49) + &bookkeeping(200)));
    let reader = AgentLogReader::new(1000, 4000);
    let first = transcript(reader.read_more(&parts(&["/l.jsonl"]), &server));
    assert_eq!(
        texts(Some(&first)).last().map(String::as_str),
        Some("answer 49")
    );
    assert!(server.calls().len() > 2);
    assert!(server.calls().len() as i32 <= 1 + AgentLogReader::LOOK_BACK_PAGES);
    assert!(reader.has_earlier());
    // What comes next is read from the end, as before.
    server.append("/l.jsonl", &log(50..=50));
    let next = transcript(reader.read_more(&parts(&["/l.jsonl"]), &server));
    assert_eq!(
        last_n(&texts(Some(&next)), 3),
        vec!["answer 49", "question 50", "answer 50"]
    );
}

#[test]
fn a_log_with_nothing_to_show_stays_empty_and_the_look_back_stops() {
    let server = FakeServer::default();
    server.put("/l.jsonl", &bookkeeping(2000));
    let reader = AgentLogReader::new(1000, 1000);
    assert_eq!(
        reader.read_more(&parts(&["/l.jsonl"]), &server),
        Ok(AgentLogReaderOutcome::Read {
            transcript: None,
            version: 1
        })
    );
    assert_eq!(
        server.calls().len() as i32,
        1 + AgentLogReader::LOOK_BACK_PAGES
    );

    // A short one is read to its start.
    let short = FakeServer::default();
    short.put("/s.jsonl", &bookkeeping(30));
    let whole = AgentLogReader::new(1000, 1000);
    assert_eq!(
        whole.read_more(&parts(&["/s.jsonl"]), &short),
        Ok(AgentLogReaderOutcome::Read {
            transcript: None,
            version: 1
        })
    );
    assert!(!whole.has_earlier());
}

#[test]
fn a_failed_look_back_is_tried_again_whole() {
    let server = FakeServer::default();
    server.put("/l.jsonl", &(log(0..=4) + &bookkeeping(100)));
    server.failing.set(Some(2));
    let reader = AgentLogReader::new(1000, 4000);
    let failed = reader.read_more(&parts(&["/l.jsonl"]), &server);
    assert!(
        failed.as_ref().is_err_and(AgentError::is_io),
        "the dropped connection was not reported: {failed:?}"
    );
    assert!(!reader.has_earlier());
    let again = transcript(reader.read_more(&parts(&["/l.jsonl"]), &server));
    assert_eq!(
        server.calls()[2].1,
        "-1000",
        "the first look starts over at the end"
    );
    assert_eq!(
        texts(Some(&again)).last().map(String::as_str),
        Some("answer 4")
    );
}

#[test]
fn what_the_agent_appends_is_read_as_it_comes_and_a_half_line_waits() {
    let server = FakeServer::default();
    server.put("/l.jsonl", &log(0..=2));
    let reader = AgentLogReader::default();
    reader
        .read_more(&parts(&["/l.jsonl"]), &server)
        .expect("a read");
    assert_eq!(
        reader.read_more(&parts(&["/l.jsonl"]), &server),
        Ok(AgentLogReaderOutcome::Unchanged)
    );

    let next = user("question 3") + "\n";
    let half = assistant("answer 3");
    server.append("/l.jsonl", &(next + &half[..30]));
    let partial = transcript(reader.read_more(&parts(&["/l.jsonl"]), &server));
    assert_eq!(
        last_n(&texts(Some(&partial)), 2),
        vec!["answer 2", "question 3"]
    );
    // The offset asked for next is the start of the half line.
    assert_eq!(
        server.calls().last().map(|call| call.1.clone()),
        Some(log(0..=2).len().to_string())
    );

    server.append("/l.jsonl", &(half[30..].to_string() + "\n"));
    let whole = transcript(reader.read_more(&parts(&["/l.jsonl"]), &server));
    assert_eq!(
        last_n(&texts(Some(&whole)), 2),
        vec!["question 3", "answer 3"]
    );
    assert_eq!(SessionTranscript::parse(&log(0..=3)), Some(whole));
}

#[test]
fn a_line_longer_than_a_stretch_makes_the_read_look_further() {
    let server = FakeServer::default();
    let image =
        r#"{"type":"user","message":{"role":"user","content":[{"type":"text","text":"see image"},"#
            .to_string()
            + &format!(
                r#"{{"type":"image","source":{{"type":"base64","data":"{}"}}}}]}}}}"#,
                "A".repeat(9000)
            );
    let text = log(0..=4) + &image + "\n" + &log(5..=5);
    server.put("/l.jsonl", &text);
    let reader = AgentLogReader::new(100, 500);
    let first = transcript(reader.read_more(&parts(&["/l.jsonl"]), &server));
    assert_eq!(
        texts(Some(&first)).last().map(String::as_str),
        Some("answer 5")
    );
    let mut last = first;
    while let Some(earlier) = reader.read_earlier(&server).expect("a read") {
        last = earlier.transcript.expect("a transcript");
    }
    assert_eq!(SessionTranscript::parse(&text), Some(last.clone()));
    assert!(texts(Some(&last)).contains(&"see image".to_string()));
}

#[test]
fn codex_files_are_read_newest_first_and_a_new_file_finishes_the_old_one() {
    let server = FakeServer::default();
    server.put("/a.jsonl", &log(0..=3));
    server.put("/b.jsonl", &log(4..=5));
    let reader = AgentLogReader::new(10_000, 10_000);
    let first = transcript(reader.read_more(&parts(&["/a.jsonl", "/b.jsonl"]), &server));
    assert_eq!(
        texts(Some(&first)).first().map(String::as_str),
        Some("question 4")
    );
    assert!(reader.has_earlier());
    let both = reader
        .read_earlier(&server)
        .expect("a read")
        .expect("an earlier stretch")
        .transcript;
    assert_eq!(
        texts(both.as_ref()).first().map(String::as_str),
        Some("question 0")
    );
    assert_eq!(reader.read_earlier(&server), Ok(None));

    // The thread was opened again: b gets its last turn, c begins.
    server.append("/b.jsonl", &log(6..=6));
    server.put("/c.jsonl", &log(7..=7));
    let later =
        transcript(reader.read_more(&parts(&["/a.jsonl", "/b.jsonl", "/c.jsonl"]), &server));
    assert_eq!(SessionTranscript::parse(&log(0..=7)), Some(later));
}

#[test]
fn a_rewritten_log_is_read_again_from_its_end() {
    let server = FakeServer::default();
    server.put("/l.jsonl", &log(0..=9));
    let reader = AgentLogReader::default();
    reader
        .read_more(&parts(&["/l.jsonl"]), &server)
        .expect("a read");
    server.put("/l.jsonl", &log(20..=20));
    assert_eq!(
        texts(Some(&transcript(
            reader.read_more(&parts(&["/l.jsonl"]), &server)
        ))),
        vec!["question 20", "answer 20"]
    );
}

#[test]
fn a_missing_log_says_so() {
    let server = FakeServer::default();
    let reader = AgentLogReader::default();
    assert_eq!(
        reader.read_more(&parts(&["/nowhere.jsonl"]), &server),
        Ok(AgentLogReaderOutcome::Missing)
    );
    assert!(!reader.has_earlier());
    server.put("/nowhere.jsonl", &log(0..=0));
    assert_eq!(
        texts(Some(&transcript(
            reader.read_more(&parts(&["/nowhere.jsonl"]), &server)
        ))),
        vec!["question 0", "answer 0"]
    );
}

#[test]
fn find_reads_back_to_the_newest_earlier_match_in_one_stretch() {
    let server = FakeServer::default();
    let mut text = log(0..=2);
    text += &(user("where is the Lighthouse Keeper") + "\n");
    // A request dump repeats the conversation; it does not count.
    text += r#"{"type":"api-request-blob","message":{"content":"lighthouse keeper again"}}"#;
    text += "\n";
    text += &log(3..=299);
    server.put("/l.jsonl", &text);
    let reader = AgentLogReader::new(2000, 2000);
    reader
        .read_more(&parts(&["/l.jsonl"]), &server)
        .expect("a read");
    let calls = server.calls().len();
    let found = reader
        .read_earlier_matching(&server, "lighthouse keeper")
        .expect("a read")
        .expect("a match");
    // One look for the line, one read from just before it to what was read.
    assert_eq!(server.finds.get(), 1);
    assert_eq!(server.calls().len(), calls + 1);
    let texts = texts(found.transcript.as_ref());
    assert!(texts.contains(&"where is the Lighthouse Keeper".to_string()));
    assert_eq!(texts.last().map(String::as_str), Some("answer 299"));
    assert!(found.entries > 500);

    // Nothing before holds it: nothing is read.
    let before = server.calls().len();
    assert_eq!(
        reader.read_earlier_matching(&server, "zebra crossing"),
        Ok(None)
    );
    assert_eq!(server.calls().len(), before);
}

#[test]
fn find_goes_on_into_an_earlier_file_once_this_one_has_no_match() {
    let server = FakeServer::default();
    server.put("/a.jsonl", &(log(0..=1) + &user("the old plan") + "\n"));
    server.put("/b.jsonl", &log(2..=199));
    let reader = AgentLogReader::new(1500, 1500);
    reader
        .read_more(&parts(&["/a.jsonl", "/b.jsonl"]), &server)
        .expect("a read");
    let mut last: Option<SessionTranscript> = None;
    for _ in 0..5 {
        let Some(step) = reader
            .read_earlier_matching(&server, "old plan")
            .expect("a read")
        else {
            break;
        };
        last = step.transcript;
        if texts(last.as_ref()).contains(&"the old plan".to_string()) {
            break;
        }
    }
    assert!(texts(last.as_ref()).contains(&"the old plan".to_string()));
    // Every line between it and the end is there, in order.
    assert_eq!(
        last_n(
            &texts(SessionTranscript::parse(&log(2..=199)).as_ref()),
            396
        ),
        last_n(&texts(last.as_ref()), 396)
    );
}

#[test]
fn the_find_script_is_the_same_as_on_ios() {
    let script = AgentLogRange::find_script("/h/x.jsonl", 4096, " It's ");
    assert_eq!(script[0], r#"f='/h/x.jsonl'; XFQ='It'\''s'; export XFQ"#);
    assert_eq!(
        script[1],
        r#"LC_ALL=C head -c 4096 "$f" 2>/dev/null | LC_ALL=C awk -v fold=1 'BEGIN { pos = 0; q = ENVIRON["XFQ"]; if (fold) q = tolower(q) } { line = fold ? tolower($0) : $0 } index(line, "\"signature\":\"") || index(line, "\"encrypted_content\":\"") { gsub(/"(signature|encrypted_content)":"[^"]*"/, "", line) } index(line, q) && !(/^\{"type":"(api-request|file-history-|last-prompt|session-owner|frame-link|atis-latch|cost-state|mode")/ || (/"isMeta":true/ && !/"origin":\{"kind":"peer"/) || /"isSidechain":true|"type":"(queue-operation|session_meta|turn_context)"/ || (/"type":"attachment"/ && !/"type":"(queued_command|file|already_read_file|directory|compact_file_reference|pdf_reference|nested_memory|invoked_skills|skill_listing|agent_listing_delta|plan_file_reference|mcp_resource|task_status|goal_status|hook_blocking_error|hook_non_blocking_error|hook_error_during_execution|hook_stopped_continuation|hook_cancelled|hook_system_message|hook_permission_decision)"/) || (/"origin":\{"kind":"/ && !/"origin":\{"kind":"(human|peer|task-notification)"/)) { at = pos } { pos += length($0) + 1 } END { if (at != "") print "xf-at " at; else print "xf-none" }'"#
    );
    assert!(AgentLogRange::find_script("/x", 1, "分页加载")[1].contains("-v fold=0"));
    assert_eq!(AgentLogRange::parse_find(b"xf-at 12\n"), Ok(Some(12)));
    assert_eq!(AgentLogRange::parse_find(b"xf-none\n"), Ok(None));
    assert!(AgentLogRange::parse_find(b"oops").is_err());
}

#[test]
fn the_reply_is_read_only_with_its_header_and_whole_lines() {
    assert_eq!(AgentLogRange::parse(b"oops\n{}\n"), None);
    assert_eq!(AgentLogRange::parse(b"xf-range 5 2 9\n"), None);
    assert_eq!(
        AgentLogRange::parse(b"xf-missing\n"),
        Some(AgentLogRangeReply::Missing)
    );
    assert_eq!(
        AgentLogRange::parse(b"xf-range 0 10 20\n{\"a\":1}\n{\"b\""),
        Some(AgentLogRangeReply::Read {
            stretch: AgentLogRangeStretch {
                start: 0,
                end: 10,
                size: 20,
                lines: b"{\"a\":1}\n".to_vec(),
            }
        })
    );
}

#[test]
fn the_script_quotes_the_path_and_drops_only_lines_the_transcript_skips() {
    let script = AgentLogRange::script(
        "/home/o'brien/.claude/x.jsonl",
        AgentLogRangeStart::Tail { bytes: 1024 },
        None,
    );
    assert_eq!(
        script[0],
        r#"f='/home/o'\''brien/.claude/x.jsonl'; s=-1024; e=end"#
    );
    assert_eq!(
        AgentLogRange::script("/x", AgentLogRangeStart::Offset { offset: 7 }, Some(99))[0],
        "f='/x'; s=7; e=99"
    );
    // The scanner reads these line types; none may be dropped.
    let read = [
        "user",
        "assistant",
        "system",
        "attachment",
        "queue-operation",
        "ai-title",
        "summary",
        "permission-mode",
        "turn_context",
        "response_item",
        "event_msg",
        "message",
    ];
    for kind in read {
        let line = format!(r#"{{"type":"{kind}""#);
        assert!(
            !AgentLogRange::DROPPED_LINE_TYPES
                .iter()
                .any(|dropped| line.starts_with(&format!(r#"{{"type":"{dropped}"#))),
            "{kind}"
        );
    }
    // The script's exact bytes.
    assert!(script[2].ends_with(
        &(r#"| LC_ALL=C grep -v -E '^\{"type":"(api-request|file-history-|last-prompt|session-owner|frame-link|atis-latch|cost-state|mode")' "#
            .to_string()
            + r#"| LC_ALL=C sed -E -e 's/"(data|signature|base64|encrypted_content)":"[A-Za-z0-9+\/=_-]{64,}"/"\1":""/g' "#
            + r#"-e 's/"image_url":"data:[^"]*"/"image_url":""/g'; fi"#)
    ));
}

/// The script itself, run by this machine's shell on a log (BSD tools on a
/// Mac, GNU ones on Linux): each stretch holds whole lines, starts where
/// the stretch before it ended, and leaves out what the transcript never
/// shows.
#[test]
fn the_script_run_by_the_shell_reads_whole_lines() {
    let dir = TempDir::new("xf log's range");
    let path_text = format!("{}/a log.jsonl", dir.text());
    let path = dir.path().join("a log.jsonl");
    let base64 = "QUJD".repeat(20);
    let lines: Vec<String> = (0..48)
        .map(|i| match i % 6 {
            2 => format!(r#"{{"type":"api-request","n":{i}}}"#),
            4 => format!(r#"{{"type":"user","n":{i},"data":"{base64}"}}"#),
            5 => format!(
                r#"{{"type":"assistant","n":{i},"text":"{}"}}"#,
                "long words ".repeat(i * 30)
            ),
            _ => format!(r#"{{"type":"user","n":{i},"text":"line {i}"}}"#),
        })
        .collect();
    let mut bytes: Vec<u8> = lines
        .iter()
        .flat_map(|line| format!("{line}\n").into_bytes())
        .collect();
    let whole = bytes.len() as i64;
    // A last line the agent is still writing.
    bytes.extend_from_slice(br#"{"type":"assistant","n":48,"te"#);
    std::fs::write(path, &bytes).expect("the log");
    let size = bytes.len() as i64;
    // Where each line starts, and the end of the last whole one.
    let mut starts = vec![0i64];
    for line in &lines {
        starts.push(starts.last().unwrap() + line.len() as i64 + 1);
    }
    // What the server sends of the lines between two line starts.
    let shown = |from: i64, to: i64| -> Vec<u8> {
        lines
            .iter()
            .zip(&starts)
            .filter(|(_, at)| **at >= from && **at < to)
            .filter(|(line, _)| !line.starts_with(r#"{"type":"api-request""#))
            .flat_map(|(line, _)| format!("{}\n", line.replace(&base64, "")).into_bytes())
            .collect()
    };
    let run = |start: AgentLogRangeStart, end: Option<i64>| -> AgentLogRangeStretch {
        let script = AgentLogRange::script(&path_text, start, end).join("\n");
        let output = Command::new("/bin/sh")
            .arg("-c")
            .arg(script)
            .output()
            .expect("a shell");
        match AgentLogRange::parse(&output.stdout) {
            Some(AgentLogRangeReply::Read { stretch }) => stretch,
            other => panic!("{start:?} {end:?}: {other:?}"),
        }
    };
    // The first line start at or after an offset.
    let line_at = |offset: i64| *starts.iter().find(|at| **at >= offset).unwrap_or(&whole);

    let all = run(AgentLogRangeStart::Tail { bytes: 1 << 20 }, None);
    assert_eq!(
        (0, whole, size),
        (all.start, all.end, all.size),
        "the line still being written waits"
    );
    assert_eq!(shown(0, whole), all.lines);

    let mut offsets: Vec<i64> = vec![
        0,
        1,
        2,
        size / 3,
        size / 2,
        whole - 1,
        whole,
        whole + 3,
        size,
    ];
    offsets.extend(starts.iter().copied().step_by(5));
    offsets.extend(starts.iter().skip(1).step_by(7).map(|at| at - 1));
    for &from in &offsets {
        for end in [
            None,
            Some(0),
            Some(line_at(from)),
            Some(line_at(from + 900)),
            Some(from + 333),
            Some(size + 9),
        ] {
            let stretch = run(AgentLogRangeStart::Offset { offset: from }, end);
            let last = end.map_or(size, |end| end.min(size));
            // From the first line that starts in the stretch to the start of
            // the last one, which may not be whole; an empty stretch at its
            // end when no line starts in it.
            let begin = starts
                .iter()
                .copied()
                .find(|at| *at >= from && *at <= last)
                .unwrap_or(last);
            let stop = starts
                .iter()
                .rev()
                .copied()
                .find(|at| *at <= last)
                .unwrap_or(0)
                .max(begin);
            assert_eq!(
                (begin, stop, size),
                (stretch.start, stretch.end, stretch.size),
                "{from} {end:?}"
            );
            assert_eq!(shown(begin, stop), stretch.lines, "{from} {end:?}");
        }
    }

    // Page by page from the end, as a reader scrolling up asks, twice as long
    // when no line starts in one: the pages join, and together they are the
    // whole log.
    let first = run(AgentLogRangeStart::Tail { bytes: 2000 }, None);
    assert_eq!(whole, first.end);
    let mut at = first.start;
    let mut pages: Vec<Vec<u8>> = vec![first.lines];
    let mut bytes = 3000;
    while at > 0 {
        let page = run(
            AgentLogRangeStart::Offset {
                offset: (at - bytes).max(0),
            },
            Some(at),
        );
        assert_eq!(at, page.end);
        if page.start == at {
            bytes *= 2;
            continue;
        }
        at = page.start;
        pages.push(page.lines);
    }
    pages.reverse();
    assert_eq!(shown(0, whole), pages.concat());
}

/// Whether Ultracode is on can be many megabytes back, where the log last
/// said it: only that word is sent, not the lines around it. Words in a
/// message, which the log escapes, say nothing.
#[test]
fn the_last_word_on_ultracode_is_found_before_what_was_read() {
    let dir = TempDir::new("xf ultra's log");
    let path = dir.path().join("a log.jsonl");
    let path_text = format!("{}/a log.jsonl", dir.text());
    let run = |lines: &[String]| {
        let mut shell = Command::new("/bin/sh");
        let output = shell.arg("-c").arg(lines.join("\n")).output();
        let output = output.expect("a shell").stdout;
        assert!(output.len() < 200, "more than the word came back");
        output
    };
    let said = |word: &str| {
        format!(r#"{{"type":"attachment","attachment":{{"type":"{word}"}},"uuid":"u1"}}"#)
    };
    let (on, off) = (said("ultra_effort_enter"), said("ultra_effort_exit"));
    let quoted = user(r#"What does {\"attachment\":{\"type\":\"ultra_effort_enter\"}} mean?"#);
    let filler = log(1..=40);
    let find = |before: &str, after: &str| {
        std::fs::write(&path, format!("{before}\n{after}")).expect("the log");
        let from = before.len() as i64 + 1;
        let script = AgentLogRange::ultracode_script(&path_text, from);
        AgentLogRange::parse_ultracode(&run(&script))
    };
    assert_eq!(
        Some(true),
        find(&format!("{filler}{on}\n{filler}"), &filler)
    );
    assert_eq!(
        Some(false),
        find(&format!("{on}\n{off}\n{filler}"), &filler)
    );
    assert_eq!(Some(true), find(&format!("{off}\n{filler}{on}"), &quoted));
    // Not there, or only in what the client has read.
    assert_eq!(None, find(&format!("{filler}{quoted}"), &on));
    assert_eq!(None, find("", ""));
    std::fs::remove_file(&path).expect("the log");
    let gone = AgentLogRange::ultracode_script(&path_text, 1000);
    assert_eq!(None, AgentLogRange::parse_ultracode(&run(&gone)));
}

// ---- gzip ----

#[test]
fn packed_output_unpacks() {
    let text: Vec<u8> = (0..40_000)
        .map(|i| format!("line {i} of the log, with some text\n"))
        .collect::<String>()
        .into_bytes();
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(&text).expect("packed");
    let packed = encoder.finish().expect("packed");
    let mut reply = b"xf-gz\n".to_vec();
    reply.extend_from_slice(&packed);
    assert_eq!(AgentPacked::unpack(&reply), Ok(text));
    assert_eq!(
        AgentPacked::unpack(b"xf-plain\nas is"),
        Ok(b"as is".to_vec())
    );
    assert_eq!(AgentPacked::unpack(b"xf-gz\n"), Ok(Vec::new()));
    assert!(AgentPacked::unpack(b"plain").is_err());
    assert!(
        AgentPacked::command(&["echo a".to_string(), "echo b".to_string()])
            .starts_with("exec /bin/sh -c 'if command -v gzip")
    );
}
