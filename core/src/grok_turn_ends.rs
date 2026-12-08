// Port of agent/GrokTurnEnds.kt in android/agent-core/src/main/kotlin/app/local1st/muxview.
// Owner: G1

use crate::prelude::*;

/// How Grok Build's turns ended, as its screen closes each one under the
/// answer: "Worked for 7.3s", "Turn cancelled by user in 3.2s.", "Turn failed
/// in 1m30s: … Try sending again.". Grok writes them to the session's
/// `updates.jsonl`, the stream its screen replays on `--resume`; its
/// `chat_history.jsonl`, the log the app reads, keeps neither the turns' ends
/// nor any time. The words are Grok Build 1.0.92's, read off its screen for
/// every kind of end.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GrokTurnEnds {
    /// By the prompt the turn answered (`prompt_index` in the chat log,
    /// `promptIndex` in the updates), in the order they ended. A prompt may
    /// have more than one: a reply to a finished background task is a turn of
    /// its own.
    pub by_prompt: IndexMap<i32, Vec<GrokTurnEndsEnd>>,
}

impl GrokTurnEnds {
    /// The awk program that keeps the prompts' indexes and the turns' ends.
    const PROGRAM: &str = r#"/"sessionUpdate":"user_message_chunk"/ { if (match($0, /"promptIndex":[0-9]+/)) print "u " substr($0, RSTART + 14, RLENGTH - 14); next } { print }"#;

    /// A turn that ended before it was done: cancelled, blocked by a hook, or
    /// failed.
    pub fn is_stop(text: &str) -> bool {
        text.starts_with("Turn cancelled")
            || text.starts_with("Turn blocked")
            || text.starts_with("Turn failed")
    }

    /// The updates file next to `log_path`, the session's
    /// `chat_history.jsonl`.
    pub fn updates_path(log_path: &str) -> String {
        let folder = log_path.rfind('/').map_or("", |slash| &log_path[..slash]);
        format!("{folder}/updates.jsonl")
    }

    /// Prints `xf-ends <from> <size>`; then, of the file's bytes from
    /// `offset`, "u <index>" for each of the person's prompts and each turn's
    /// end as Grok wrote it, and nothing else of a file that holds every
    /// streamed piece of the conversation; then `xf-upto <bytes>`, how many of
    /// those bytes were whole lines. A last line Grok is still writing waits
    /// for the next reading: its start is looked for in the file's last 4 MB,
    /// and if it is not there nothing is read this time. A file shorter than
    /// `offset` (written anew) is read from its start; `xf-no-ends` where
    /// there is none. The first unescaped `"promptIndex":` of a line is its
    /// key: in a message's text a quote is escaped.
    ///
    /// grep picks the lines: the file runs to tens of megabytes, where awk
    /// alone is ten times slower. macOS's `tail -c +N` copies a byte at a
    /// time, so the first reading goes through `head`, and BSD head takes no
    /// `-c 0`. Checked with BSD (macOS), GNU with mawk (Debian) and BusyBox
    /// (Alpine) tools.
    pub fn command(log_path: &str, offset: i64) -> Vec<String> {
        vec![
            format!(
                "f={}; o={}",
                AgentShell::quote(&Self::updates_path(log_path)),
                offset.max(0)
            ),
            [
                r#"if [ -r "$f" ]; then s=$(wc -c < "$f" | tr -d ' '); [ "$s" -lt "$o" ] && o=0; echo "xf-ends $o $s"; n=$s;"#,
                r#" if [ "$s" -gt "$o" ] && [ -n "$(tail -c +$s "$f" | head -c 1)" ]; then w=$((s - o)); [ "$w" -gt 4194304 ] && w=4194304;"#,
                r#" p=$(tail -c +$((s - w + 1)) "$f" | head -c $w | tail -n 1 | wc -c | tr -d ' '); n=$((s - p)); [ "$p" -ge "$w" ] && n=$o; fi;"#,
                r#" if [ "$n" -gt "$o" ]; then if [ "$o" -gt 0 ]; then tail -c +$((o + 1)) "$f" | head -c $((n - o)); else head -c $n "$f"; fi"#,
                r#" | LC_ALL=C grep -E '"sessionUpdate":"(user_message_chunk|turn_completed)"' | LC_ALL=C awk "#,
                &AgentShell::quote(Self::PROGRAM),
                "; fi;",
                r#" echo "xf-upto $((n - o))"; else echo xf-no-ends; fi"#,
            ]
            .concat(),
        ]
    }

    /// `reading` carried on with what the command printed. `None` for a reply
    /// that is not the command's, or one cut short on the way: the next
    /// reading asks again from where this one stood.
    pub fn read(output: &[u8], reading: &GrokTurnEndsReading) -> Option<GrokTurnEndsReading> {
        let text = kt::string_from_utf8(output);
        let lines = split_lines(&text);
        let header = *lines.first()?;
        if header == "xf-no-ends" {
            return Some(GrokTurnEndsReading::default());
        }
        let fields: Vec<&str> = header.split(' ').collect();
        if fields.len() != 3 || fields[0] != "xf-ends" {
            return None;
        }
        let from = kt::to_long_or_null(fields[1])?;
        let fresh = GrokTurnEndsReading::default();
        let start = if from == reading.offset {
            reading
        } else {
            &fresh
        };
        if start.offset != from {
            return None;
        }
        let mut prompt = start.prompt;
        let mut by_prompt = start.ends.by_prompt.clone();
        let mut upto: Option<i64> = None;
        for line in &lines[1..] {
            if let Some(rest) = line.strip_prefix("xf-upto ") {
                upto = kt::to_long_or_null(kt::trim(rest));
            } else if let Some(rest) = line.strip_prefix("u ") {
                prompt = kt::to_int_or_null(kt::trim(rest));
            } else {
                let Some(at) = prompt else { continue };
                let Some(end) = Self::end(line) else { continue };
                by_prompt.entry(at).or_default().push(end);
            }
        }
        let done = upto?;
        Some(GrokTurnEndsReading {
            offset: from.wrapping_add(done),
            prompt,
            ends: GrokTurnEnds { by_prompt },
        })
    }

    /// A `turn_completed` line of the updates file.
    pub fn end(line: &str) -> Option<GrokTurnEndsEnd> {
        let root = Json::parse(line).ok()?.into_obj()?;
        let params = root.get("params")?.as_obj()?;
        let update = params.get("update")?.as_obj()?;
        if update.get("sessionUpdate").and_then(JsonVal::as_str) != Some("turn_completed") {
            return None;
        }
        let meta = params.get("_meta").and_then(JsonVal::as_obj);
        let at = meta
            .and_then(|meta| meta.get("agentTimestampMs"))
            .and_then(JsonVal::as_num)
            .map(|ms| ms as i64)
            .or_else(|| {
                root.get("timestamp")
                    .and_then(JsonVal::as_num)
                    .map(|seconds| (seconds * 1000.0) as i64)
            });
        let meta_string = |key: &str| {
            meta.and_then(|meta| meta.get(key))
                .and_then(JsonVal::as_str)
        };
        let (text, failed) = Self::words(
            update.get("stop_reason").and_then(JsonVal::as_str),
            update.get("elapsed_ms").and_then(JsonVal::as_num),
            meta_string("cancellationCategory"),
            meta_string("cancelTrigger"),
            update.get("agent_result").and_then(JsonVal::as_str),
        );
        Some(GrokTurnEndsEnd {
            text,
            at_millis: at,
            failed,
        })
    }

    /// Grok's line for a turn that ended so, and whether it failed. A stop
    /// reason it does not name (`max_tokens`, `refusal`, a new one) reads as
    /// a finished turn, as on its screen.
    pub fn words(
        stop_reason: Option<&str>,
        elapsed_ms: Option<f64>,
        category: Option<&str>,
        trigger: Option<&str>,
        result: Option<&str>,
    ) -> (String, bool) {
        let took = elapsed_ms.map_or(String::new(), |ms| format!(" in {}", Self::duration(ms)));
        match stop_reason {
            Some("cancelled") => (
                format!("{}{took}.", Self::cancelled(category, trigger)),
                false,
            ),
            Some("error") => {
                let mut message = kt::trim(result.unwrap_or(""));
                if let Some(cut) = message.strip_suffix('.') {
                    message = cut;
                }
                if message.is_empty() || message == "Request failed" {
                    message = "Something went wrong";
                }
                (
                    format!("Turn failed{took}: {message}. Try sending again."),
                    true,
                )
            }
            Some("interrupted") => {
                let message = result
                    .map(kt::trim)
                    .filter(|text| !text.is_empty())
                    .unwrap_or(
                        "Grok stopped before this turn finished (the agent process exited or was \
                     restarted). Committed tool results were kept.",
                    );
                (format!("Turn failed{took}: {message}"), true)
            }
            _ => match elapsed_ms {
                None => ("Turn completed.".to_string(), false),
                Some(ms) => (format!("Worked for {}", Self::duration(ms)), false),
            },
        }
    }

    /// Why a cancelled turn stopped: the kind of cancel, then the gesture that
    /// asked for it.
    pub fn cancelled(category: Option<&str>, trigger: Option<&str>) -> String {
        match category {
            Some("PermissionCancelled") => {
                "Turn cancelled because a permission prompt was dismissed"
            }
            Some("PermissionRejected") => "Turn cancelled because a permission was denied",
            Some("HookStopped") => "Turn cancelled by a hook",
            Some("HookDenied") => "Turn blocked by a hook",
            Some("max_turns_reached") => "Turn cancelled after reaching the turn limit",
            _ => match trigger {
                Some("ctrl_c" | "esc" | "mouse" | "dashboard_stop") => "Turn cancelled by user",
                Some("session_close" | "session_delete") => {
                    "Turn cancelled because the session closed"
                }
                Some("shutdown") => "Turn cancelled because the session shut down",
                _ => "Turn cancelled",
            },
        }
        .to_string()
    }

    /// How long, as Grok writes it: "9.9s" under ten seconds, then "12s",
    /// "1m5s", "1h0m"; each unit cut, not rounded.
    pub fn duration(ms: f64) -> String {
        // Java's `maxOf(0.0, ms)`: NaN stays NaN, and -0.0 gives 0.0.
        let value = if ms.is_nan() || ms > 0.0 { ms } else { 0.0 };
        if value < 10_000.0 {
            return format!("{}s", kt::format_fixed(value / 1000.0, 1));
        }
        let seconds = (value / 1000.0) as i64;
        if seconds < 60 {
            return format!("{seconds}s");
        }
        if seconds < 3600 {
            return format!("{}m{}s", seconds / 60, seconds % 60);
        }
        format!("{}h{}m", seconds / 3600, seconds % 3600 / 60)
    }
}

/// Lines split at line feeds only: a message may hold a raw U+2028.
fn split_lines(text: &str) -> Vec<&str> {
    text.split('\n').filter(|line| !line.is_empty()).collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GrokTurnEndsEnd {
    /// Grok's words for it.
    pub text: String,
    /// When it ended (ms).
    pub at_millis: Option<i64>,
    /// A failure, which Grok sets off with a bar.
    pub failed: bool,
}

/// What has been read of a session's updates file, which only grows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GrokTurnEndsReading {
    /// How far it has been read: always the end of a line.
    pub offset: i64,
    /// The prompt the turn under way answers.
    pub prompt: Option<i32>,
    pub ends: GrokTurnEnds,
}
