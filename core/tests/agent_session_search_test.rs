// Port of agent/AgentSessionSearchTest.kt in
// android/agent-core/src/test/kotlin/app/local1st/muxview, itself a port of
// `apple/Tests/MuxviewCoreTests/AgentSessionSearchTests.swift`.

use muxview_core::prelude::*;

fn session(id: &str, size: i64, title: Option<&str>, earlier: &[&str]) -> AgentSession {
    AgentSession {
        title: title.map(str::to_string),
        earlier_parts: earlier.iter().map(|part| part.to_string()).collect(),
        ..AgentSession::new(id, AgentKind::Claude, format!("/h/{id}.jsonl"), 0.0, size)
    }
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| item.to_string()).collect()
}

#[test]
fn the_text_is_looked_for_as_the_log_spells_it() {
    assert_eq!(
        AgentSessionSearch::json_escaped(r#"say "hi" \ now"#),
        r#"say \"hi\" \\ now"#
    );
    assert_eq!(AgentSessionSearch::json_escaped("a\tb\nc"), r"a\tb\nc");
    assert_eq!(AgentSessionSearch::json_escaped("分页加载"), "分页加载");
    assert!(AgentSessionSearch::ignores_case("Herdr"));
    assert!(!AgentSessionSearch::ignores_case("分页 2"));
}

#[test]
fn short_queries_wait_except_one_character_of_chinese() {
    assert!(!AgentSessionSearch::is_searchable(" a "));
    assert!(AgentSessionSearch::is_searchable("ab"));
    assert!(AgentSessionSearch::is_searchable("页"));
}

#[test]
fn the_script_quotes_the_text_and_the_files() {
    let script = AgentSessionSearch::script(" it's ", &strings(&["/h/a b.jsonl", "/h/c.jsonl"]));
    assert!(script[3].contains("XFI=1 perl"), "{}", script[3]);
    assert!(
        script[4].starts_with("xf_find '/h/a b.jsonl' '/h/c.jsonl' | while"),
        "{}",
        script[4]
    );
    assert_eq!(script.last().map(String::as_str), Some("echo xf-done"));
    assert!(!AgentSessionSearch::script("分页", &strings(&["/x"]))[3].contains(" -i"));
    assert!(AgentSessionSearch::script("分页", &strings(&["/x"]))[3].contains("XFI= perl"));
    // Byte for byte as on iOS.
    assert_eq!(
        script[2],
        r#"q='it'\''s'; v='!(/^\{"type":"(api-request|file-history-|last-prompt|session-owner|frame-link|atis-latch|cost-state|mode")/ || (/"isMeta":true/ && !/"origin":\{"kind":"peer"/) || /"isSidechain":true|"type":"(queue-operation|session_meta|turn_context)"/ || (/"type":"attachment"/ && !/"type":"(queued_command|file|already_read_file|directory|compact_file_reference|pdf_reference|nested_memory|invoked_skills|skill_listing|agent_listing_delta|plan_file_reference|mcp_resource|task_status|goal_status|hook_blocking_error|hook_non_blocking_error|hook_error_during_execution|hook_stopped_continuation|hook_cancelled|hook_system_message|hook_permission_decision)"/) || (/"origin":\{"kind":"/ && !/"origin":\{"kind":"(human|peer|task-notification)"/)) && length($0) <= 262144 { if (/"tool_use_id":"|"type":"(tool_use|function_call|function_call_output|custom_tool_call|custom_tool_call_output|local_shell_call)"/) t[nt++ % 3] = $0; else m[nm++ % 3] = $0 } END { for (i = (nm > 3 ? nm - 3 : 0); i < nm; i++) print "xf-line " m[i % 3]; for (i = (nt > 3 ? nt - 3 : 0); i < nt; i++) print "xf-tool " t[i % 3] }'"#
    );
    assert_eq!(
        script[3],
        r#"if $g --version 2>/dev/null | head -n 1 | grep -q GNU || ! command -v perl >/dev/null 2>&1; then xf_find() { LC_ALL=C $g -l -F -i -e "$q" -- "$@" 2>/dev/null; }; xf_lines() { LC_ALL=C $g -F -i -e "$q" < "$1" 2>/dev/null; }; else xf_find() { XFQ="$q" XFI=1 perl -e 'my $q = quotemeta $ENV{XFQ}; my $re = $ENV{XFI} ? qr/$q/i : qr/$q/; for my $f (@ARGV) { open(my $h, "<", $f) or next; while (my $l = <$h>) { if ($l =~ $re) { print "$f\n"; last } } close $h }' -- "$@" 2>/dev/null; }; xf_lines() { XFQ="$q" XFI=1 perl -e 'my $q = quotemeta $ENV{XFQ}; my $re = $ENV{XFI} ? qr/$q/i : qr/$q/; while (my $l = <STDIN>) { print $l if $l =~ $re }' < "$1" 2>/dev/null; }; fi"#
    );
    assert_eq!(
        script[4],
        r#"xf_find '/h/a b.jsonl' '/h/c.jsonl' | while IFS= read -r f; do l=$(xf_lines "$f" | LC_ALL=C sed -E -e 's/"(data|signature|base64|encrypted_content)":"[A-Za-z0-9+\/=_-]{64,}"/"\1":""/g' -e 's/"image_url":"data:[^"]*"/"image_url":""/g' | LC_ALL=C $g -F -i -e "$q" | LC_ALL=C awk "$v"); [ -n "$l" ] && printf 'xf-hit %s\n%s\n' "$f" "$l"; done"#
    );
}

/// The server leaves out the lines the transcript never shows; thinking
/// shows, so it counts.
#[test]
fn the_server_keeps_only_lines_the_transcript_may_show() {
    let program = AgentSessionSearch::shown_lines();
    for hidden in ["queue-operation", "session_meta", "turn_context"] {
        assert!(program.contains(hidden), "{hidden}");
    }
    // Thinking and Codex's reasoning show on the session screen, so Find
    // counts them.
    assert!(!program.contains("thinking"), "{program}");
    assert!(!program.contains("reasoning"), "{program}");
    assert!(program.contains(r#""isMeta":true"#), "{program}");
    assert!(
        program.contains("(human|peer|task-notification)"),
        "{program}"
    );
    // A file read in shows as "Read …"; reminders for the model do not.
    assert!(program.contains("|file|"), "{program}");
    assert!(!program.contains("total_tokens_reminder"), "{program}");
}

#[test]
fn hits_and_their_lines_are_read() {
    let output = [
        "xf-hit /h/a.jsonl",
        r#"xf-line {"type":"user","n":1}"#,
        r#"xf-line {"type":"user","n":2}"#,
        r#"xf-tool {"type":"user","tool_use_id":"t"}"#,
        "xf-hit /h/b c.jsonl",
        r#"xf-line {"type":"assistant"}"#,
        "xf-done",
    ]
    .join("\n");
    let (hits, complete) = AgentSessionSearch::parse(&output);
    assert!(complete);
    assert_eq!(
        hits,
        vec![
            AgentSessionSearchHit {
                lines: strings(&[r#"{"type":"user","n":1}"#, r#"{"type":"user","n":2}"#]),
                tool_lines: strings(&[r#"{"type":"user","tool_use_id":"t"}"#]),
                ..AgentSessionSearchHit::new("/h/a.jsonl")
            },
            AgentSessionSearchHit {
                lines: strings(&[r#"{"type":"assistant"}"#]),
                ..AgentSessionSearchHit::new("/h/b c.jsonl")
            },
        ]
    );
    assert!(!AgentSessionSearch::parse("xf-hit /h/a.jsonl\n").1);
}

fn verify(lines: &[&str], tools: &[&str], query: &str) -> Option<String> {
    let hit = AgentSessionSearchHit {
        lines: strings(lines),
        tool_lines: strings(tools),
        ..AgentSessionSearchHit::new("/a")
    };
    AgentSessionSearch::verify(&hit, query)
}

/// A search for 危险 opened a session whose only mention was in a tool's
/// output, cut short on screen: Find said no matches (11-15).
#[test]
fn only_words_the_conversation_shows_count() {
    let typed = r#"{"type":"user","origin":{"kind":"human"},"message":{"role":"user","content":"迁移脚本直接跑在线上库很危险。先在测试库上试一遍吧"}}"#;
    let answer = r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Writing to their files is **dangerous**, so it asks first."}]}}"#;
    let reminder = r#"{"type":"user","origin":{"kind":"human"},"message":{"role":"user","content":"Go on<system-reminder>危险 hidden note</system-reminder>"}}"#;
    let peer = r#"{"type":"user","origin":{"kind":"peer"},"message":{"role":"user","content":"<cross-session-message>危险</cross-session-message>"}}"#;
    let title = r#"{"type":"ai-title","aiTitle":"危险删除确认","sessionId":"s"}"#;
    let summary = r#"{"type":"user","isCompactSummary":true,"message":{"role":"user","content":"Summary: the user said deleting is 危险"}}"#;
    let short_output = r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","is_error":true,"content":"error: 危险 path refused"}]}}"#;
    let long_output = r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":""#
        .to_string()
        + &r"line of output\n".repeat(200)
        + r#"危险"}]}}"#;

    assert_eq!(
        verify(&[typed], &[], "危险").as_deref(),
        Some("迁移脚本直接跑在线上库很危险。先在测试库上试一遍吧")
    );
    assert_eq!(
        verify(&[answer], &[], "DANGEROUS").as_deref(),
        Some("Writing to their files is **dangerous**, so it asks first.")
    );
    assert_eq!(verify(&[reminder], &[], "危险"), None);
    // Another session's message shows, as the screen labels it.
    assert_eq!(verify(&[peer], &[], "危险").as_deref(), Some("危险"));
    assert_eq!(
        verify(&[title], &[], "危险").as_deref(),
        Some("危险删除确认")
    );
    assert_eq!(
        verify(&[summary], &[], "危险").as_deref(),
        Some("the user said deleting is 危险")
    );
    assert_eq!(
        verify(&[], &[short_output], "危险").as_deref(),
        Some("error: 危险 path refused")
    );
    // A tool's output counts all through: the screen opens it in full at the
    // match.
    assert_eq!(
        verify(&[], &[&long_output], "危险").as_deref(),
        Some("of output line of output line of output 危险")
    );
    // A request dump is still not the conversation.
    assert_eq!(
        verify(&[], &[r#"{"type":"api-request","body":"危险"}"#], "危险"),
        None
    );
    assert_eq!(
        verify(&[typed], &[short_output], "危险").as_deref(),
        Some("迁移脚本直接跑在线上库很危险。先在测试库上试一遍吧")
    );
    assert_eq!(
        verify(&[typed, reminder], &[], "危险").as_deref(),
        Some("迁移脚本直接跑在线上库很危险。先在测试库上试一遍吧")
    );
}

#[test]
fn the_words_around_a_match_keep_whole_characters() {
    let text = "😀".repeat(60) + " the match " + &"中".repeat(120);
    let words = AgentSessionSearch::snippet("MATCH", &text, 40, 90).expect("a snippet");
    assert!(words.contains("the match"), "{words}");
    assert!(!words.contains('\u{FFFD}'));
    // Kotlin checks the words do not start with half of an emoji: here they
    // start with the whole one the cut fell in.
    assert!(words.starts_with('😀'), "{words}");
}

#[test]
fn batches_go_newest_first_and_start_small() {
    let sessions: Vec<AgentSession> = (0..10)
        .map(|i| session(&format!("s{i}"), 40 << 20, None, &[]))
        .collect();
    let batches = AgentSessionSearch::batches(&sessions, &[100 << 20, 200 << 20], 150);
    assert_eq!(
        batches.iter().map(Vec::len).collect::<Vec<_>>(),
        vec![3, 5, 2]
    );
    assert_eq!(
        batches
            .first()
            .and_then(|batch| batch.first())
            .map(String::as_str),
        Some("/h/s0.jsonl")
    );
    let codex = session("t", 1, None, &["/h/t-1.jsonl"]);
    assert_eq!(
        AgentSessionSearch::batches(
            &[codex],
            &AgentSessionSearch::BATCH_SIZES,
            AgentSessionSearch::MAX_FILES
        ),
        vec![strings(&["/h/t.jsonl", "/h/t-1.jsonl"])]
    );
}

#[test]
fn titles_match_without_regard_to_case() {
    assert!(AgentSessionSearch::title_matches(
        &session("a", 1, Some("Paged session list"), &[]),
        "paged"
    ));
    assert!(!AgentSessionSearch::title_matches(
        &session("a", 1, Some("Paged"), &[]),
        "search"
    ));
}
