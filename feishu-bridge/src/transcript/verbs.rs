//! What Claude Code says a call is doing while it runs: the description the
//! model gave it, its first verb and the verbs after "and", "then" or a comma
//! made "-ing" ("Wait for the emulator and check the app" is "Waiting for the
//! emulator and checking the app"). These are Claude Code 2.1.330's own rules
//! and word lists, so the words match its screen.

/// Past forms that differ from the verb (`began`), for telling a verb from
/// a word that only looks like one.
const IRREGULAR: &[(&str, &str)] = &[
    ("begin", "began"),
    ("bind", "bound"),
    ("bring", "brought"),
    ("build", "built"),
    ("buy", "bought"),
    ("catch", "caught"),
    ("choose", "chose"),
    ("come", "came"),
    ("cut", "cut"),
    ("debug", "debugged"),
    ("dig", "dug"),
    ("do", "did"),
    ("draw", "drew"),
    ("feed", "fed"),
    ("feel", "felt"),
    ("fight", "fought"),
    ("find", "found"),
    ("fly", "flew"),
    ("forget", "forgot"),
    ("freeze", "froze"),
    ("get", "got"),
    ("give", "gave"),
    ("go", "went"),
    ("have", "had"),
    ("hide", "hid"),
    ("hit", "hit"),
    ("hold", "held"),
    ("input", "input"),
    ("keep", "kept"),
    ("know", "knew"),
    ("lead", "led"),
    ("leave", "left"),
    ("let", "let"),
    ("lose", "lost"),
    ("make", "made"),
    ("mean", "meant"),
    ("meet", "met"),
    ("override", "overrode"),
    ("overwrite", "overwrote"),
    ("pay", "paid"),
    ("put", "put"),
    ("quit", "quit"),
    ("read", "read"),
    ("rebuild", "rebuilt"),
    ("redo", "redid"),
    ("rerun", "reran"),
    ("reset", "reset"),
    ("rewrite", "rewrote"),
    ("run", "ran"),
    ("see", "saw"),
    ("seek", "sought"),
    ("send", "sent"),
    ("set", "set"),
    ("show", "showed"),
    ("shut", "shut"),
    ("sit", "sat"),
    ("sleep", "slept"),
    ("spend", "spent"),
    ("spin", "spun"),
    ("split", "split"),
    ("spread", "spread"),
    ("stand", "stood"),
    ("sweep", "swept"),
    ("sync", "synced"),
    ("take", "took"),
    ("teach", "taught"),
    ("tear", "tore"),
    ("tell", "told"),
    ("think", "thought"),
    ("throw", "threw"),
    ("understand", "understood"),
    ("undo", "undid"),
    ("unset", "unset"),
];

/// Irregular past forms Claude Code knows besides those above.
const MORE_IRREGULAR: &[(&str, &str)] = &[
    ("win", "won"),
    ("unwrap", "unwrapped"),
    ("unzip", "unzipped"),
    ("write", "wrote"),
];

/// "-ing" forms the spelling rules get wrong.
const GERUNDS: &[(&str, &str)] = &[
    ("begin", "beginning"),
    ("commit", "committing"),
    ("control", "controlling"),
    ("debug", "debugging"),
    ("emit", "emitting"),
    ("equip", "equipping"),
    ("forget", "forgetting"),
    ("format", "formatting"),
    ("input", "inputting"),
    ("occur", "occurring"),
    ("omit", "omitting"),
    ("output", "outputting"),
    ("permit", "permitting"),
    ("prefer", "preferring"),
    ("quit", "quitting"),
    ("refer", "referring"),
    ("rerun", "rerunning"),
    ("reset", "resetting"),
    ("screenshot", "screenshotting"),
    ("snapshot", "snapshotting"),
    ("submit", "submitting"),
    ("sync", "syncing"),
    ("transfer", "transferring"),
    ("unset", "unsetting"),
    ("unwrap", "unwrapping"),
    ("unzip", "unzipping"),
];

/// Participles, which never start a description's verb.
const PARTICIPLES: &[&str] = &[
    "been",
    "broken",
    "chosen",
    "done",
    "drawn",
    "driven",
    "eaten",
    "fallen",
    "forgotten",
    "given",
    "gone",
    "grown",
    "hidden",
    "known",
    "ridden",
    "risen",
    "seen",
    "shown",
    "spoken",
    "taken",
    "thrown",
    "torn",
    "worn",
    "written",
];

/// Verbs that are as often other words, so a later clause never starts with
/// them.
const AMBIGUOUS: &[&str] = &[
    "output",
    "input",
    "lead",
    "feed",
    "spread",
    "set",
    "cut",
    "split",
    "hit",
    "let",
    "put",
    "quit",
    "shut",
    "read",
    "go",
    "make",
    "dig",
    "tear",
    "win",
    "fly",
    "spin",
    "control",
    "permit",
    "have",
    "hold",
    "keep",
    "mean",
    "feel",
    "do",
    "see",
    "know",
    "think",
    "understand",
];

/// The verbs a description may start with, and a later clause too.
const VERBS: &[&str] = &[
    "add",
    "analyze",
    "append",
    "apply",
    "archive",
    "assert",
    "attempt",
    "autofix",
    "await",
    "benchmark",
    "bisect",
    "call",
    "capture",
    "check",
    "clone",
    "collect",
    "compare",
    "compile",
    "compute",
    "confirm",
    "connect",
    "convert",
    "copy",
    "count",
    "create",
    "curl",
    "decode",
    "delete",
    "deploy",
    "detect",
    "discard",
    "dismiss",
    "display",
    "download",
    "dump",
    "edit",
    "emit",
    "enable",
    "encode",
    "ensure",
    "enumerate",
    "evaluate",
    "execute",
    "expand",
    "expect",
    "export",
    "extract",
    "fetch",
    "fill",
    "filter",
    "fix",
    "flush",
    "focus",
    "follow",
    "generate",
    "grep",
    "identify",
    "ignore",
    "import",
    "include",
    "inject",
    "insert",
    "inspect",
    "install",
    "invoke",
    "kill",
    "launch",
    "lint",
    "list",
    "load",
    "locate",
    "loop",
    "measure",
    "merge",
    "monitor",
    "move",
    "navigate",
    "normalize",
    "parse",
    "patch",
    "pick",
    "ping",
    "pipe",
    "poll",
    "post",
    "prepare",
    "preview",
    "print",
    "probe",
    "profile",
    "prune",
    "publish",
    "pull",
    "push",
    "queue",
    "rebase",
    "recheck",
    "record",
    "recover",
    "redirect",
    "reduce",
    "refresh",
    "regenerate",
    "reinstall",
    "relaunch",
    "reload",
    "remove",
    "rename",
    "render",
    "reopen",
    "repeat",
    "replay",
    "reply",
    "report",
    "request",
    "resolve",
    "restart",
    "restore",
    "retry",
    "revert",
    "save",
    "scan",
    "screenshot",
    "scroll",
    "search",
    "select",
    "serialize",
    "serve",
    "settle",
    "skip",
    "snapshot",
    "sort",
    "spawn",
    "squash",
    "stage",
    "start",
    "stash",
    "stop",
    "strip",
    "summarize",
    "switch",
    "sync",
    "tail",
    "tally",
    "test",
    "toggle",
    "touch",
    "trace",
    "track",
    "trigger",
    "trim",
    "truncate",
    "try",
    "typecheck",
    "unblock",
    "uninstall",
    "unlink",
    "unmount",
    "unpack",
    "update",
    "upgrade",
    "upload",
    "validate",
    "verify",
    "visit",
    "wait",
    "walk",
    "warn",
    "wipe",
];

/// Words after a clause's verb that make it a statement, not an action
/// ("check is slow"): the verb is then left as it is.
const STATEMENT_WORDS: &[&str] = &[
    "is",
    "are",
    "was",
    "were",
    "has",
    "have",
    "do",
    "does",
    "did",
    "will",
    "would",
    "should",
    "can",
    "could",
    "passes",
    "passed",
    "fails",
    "failed",
    "exists",
    "works",
    "worked",
    "succeeds",
    "succeeded",
    "stays",
    "remains",
    "looks",
    "runs",
    "ran",
    "not",
    "if",
    "when",
    "unless",
    "whether",
];

const PREFIXES: &[&str] = &[
    "re", "un", "de", "pre", "co", "sub", "over", "out", "mis", "auto", "post",
];

fn irregular(word: &str) -> Option<&'static str> {
    IRREGULAR
        .iter()
        .chain(MORE_IRREGULAR.iter())
        .find(|(verb, _)| *verb == word)
        .map(|(_, past)| *past)
}

fn gerund_exception(word: &str) -> Option<&'static str> {
    GERUNDS
        .iter()
        .find(|(verb, _)| *verb == word)
        .map(|(_, gerund)| *gerund)
}

/// A past form or participle, which can't be the verb a description starts with.
fn is_past(word: &str) -> bool {
    PARTICIPLES.contains(&word)
        || IRREGULAR
            .iter()
            .chain(MORE_IRREGULAR.iter())
            .any(|(verb, past)| verb != past && *past == word)
}

/// A verb a later clause may start with.
fn is_clause_verb(word: &str) -> bool {
    if AMBIGUOUS.contains(&word) {
        return false;
    }
    VERBS.contains(&word) || irregular(word).is_some() || gerund_exception(word).is_some()
}

fn vowels(word: &str) -> usize {
    word.chars()
        .filter(|c| "aeiou".contains(c.to_ascii_lowercase()))
        .count()
}

/// Ends consonant, vowel, consonant (not w, x or y): its last letter doubles.
fn ends_short(word: &str) -> bool {
    let tail: Vec<char> = word
        .chars()
        .rev()
        .take(3)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    let [last, middle, first] = tail[..] else {
        return false;
    };
    !"aeiou".contains(first) && "aeiou".contains(middle) && "bcdfghjklmnpqrstvz".contains(last)
}

/// "wait" → "waiting", "run" → "running", "make" → "making".
fn gerund(word: &str) -> String {
    let lower = word.to_ascii_lowercase();
    if let Some(form) = gerund_exception(&lower) {
        return form.to_owned();
    }
    if lower.ends_with("ie") {
        return format!("{}ying", &word[..word.len() - 2]);
    }
    if lower.ends_with('e')
        && !lower.ends_with("ee")
        && !lower.ends_with("oe")
        && !lower.ends_with("ye")
    {
        return format!("{}ing", &word[..word.len() - 1]);
    }
    if ends_short(word) && vowels(word) == 1 {
        let last = &word[word.len() - 1..];
        return format!("{word}{last}ing");
    }
    if lower.ends_with('c') {
        return format!("{word}king");
    }
    format!("{word}ing")
}

/// `form` with the first letter of `like` in its case.
fn cased(like: &str, form: &str) -> String {
    if like.starts_with(|c: char| c.is_ascii_uppercase()) {
        let mut chars = form.chars();
        chars
            .next()
            .map(|c| c.to_ascii_uppercase().to_string() + chars.as_str())
            .unwrap_or_default()
    } else {
        form.to_owned()
    }
}

/// A word that may be a verb in its plain form.
fn looks_like_verb(word: &str) -> bool {
    let n = word.len();
    if !(2..=16).contains(&n) || !word.bytes().all(|b| b.is_ascii_alphabetic()) {
        return false;
    }
    if word == word.to_ascii_uppercase() {
        return false;
    }
    let lower = word.to_ascii_lowercase();
    if is_past(&lower) {
        return false;
    }
    if irregular(&lower).is_some() {
        return true;
    }
    if lower.ends_with("ing") && n > 4 {
        return false;
    }
    if lower.ends_with("ed") && !lower.ends_with("eed") && n > 3 {
        return false;
    }
    if lower.ends_with('s') && !lower.ends_with("ss") && !lower.ends_with("us") && n > 3 {
        return false;
    }
    lower.contains(['a', 'e', 'i', 'o', 'u', 'y'])
}

fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// The text after a clause's verb makes the clause a statement ("check is
/// slow"): one of the words above within its first three.
fn reads_as_statement(rest: &str) -> bool {
    let mut rest = rest;
    for _ in 0..3 {
        let trimmed = rest.trim_start();
        if trimmed.len() == rest.len() {
            return false;
        }
        rest = trimmed;
        let statement = STATEMENT_WORDS.iter().any(|word| {
            rest.strip_prefix(word).is_some_and(|after| {
                let after = after
                    .strip_prefix("n't")
                    .or_else(|| after.strip_prefix("n\u{2019}t"))
                    .unwrap_or(after);
                !after.starts_with(is_word_char)
            })
        });
        if statement {
            return true;
        }
        let word = rest.chars().take_while(|&c| is_word_char(c)).count();
        if word == 0 {
            return false;
        }
        rest = &rest[word..];
    }
    false
}

/// Where a lowercase word of 2 to 16 letters starts at `at` and ends before
/// a space, a comma, `;`, `!`, `?`, a full stop or the end.
fn clause_word(text: &str, at: usize) -> Option<usize> {
    let len = text[at..]
        .bytes()
        .take_while(|b| b.is_ascii_lowercase())
        .count();
    if !(2..=16).contains(&len) {
        return None;
    }
    let end = at + len;
    let after = &text[end..];
    let ends = match after.chars().next() {
        None => true,
        Some(c) if c.is_whitespace() || ",;!?".contains(c) => true,
        Some('.') => after[1..].chars().next().is_none_or(char::is_whitespace),
        _ => false,
    };
    ends.then_some(end)
}

/// After `at`: one or more "and"/"then" (any case of the first letter when
/// `capital`), each followed by spaces. The ends of each, in order.
fn connectors(text: &str, mut at: usize, capital: bool) -> Vec<usize> {
    let mut ends = Vec::new();
    loop {
        let rest = &text[at..];
        let word = ["and", "then", "And", "Then"]
            .iter()
            .take(if capital { 4 } else { 2 })
            .find(|w| rest.starts_with(**w));
        let Some(word) = word else { break };
        let spaces = rest[word.len()..]
            .chars()
            .take_while(|c| c.is_whitespace())
            .map(char::len_utf8)
            .sum::<usize>();
        if spaces == 0 {
            break;
        }
        at += word.len() + spaces;
        ends.push(at);
    }
    ends
}

/// The verbs that start later clauses (after "and", "then" or a comma), as
/// `form` makes them.
fn later_clauses(text: &str, form: fn(&str) -> String) -> String {
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    let mut at = 0;
    while at < text.len() {
        let mut found = None;
        // "and check", "then fix": not inside a word.
        let starts_word = text[..at]
            .chars()
            .next_back()
            .is_none_or(|c| !is_word_char(c) && c != '-');
        if starts_word {
            found = connectors(text, at, true)
                .iter()
                .rev()
                .find_map(|&start| clause_word(text, start).map(|end| (start, end)));
        }
        // ", check", ", and then fix".
        if found.is_none() && text[at..].starts_with(',') {
            let spaces = text[at + 1..]
                .chars()
                .take_while(|c| c.is_whitespace())
                .map(char::len_utf8)
                .sum::<usize>();
            if spaces > 0 {
                let start = at + 1 + spaces;
                let mut starts = vec![start];
                starts.extend(connectors(text, start, false));
                found = starts
                    .iter()
                    .rev()
                    .find_map(|&start| clause_word(text, start).map(|end| (start, end)));
            }
        }
        match found {
            Some((start, end)) => {
                let word = &text[start..end];
                if is_clause_verb(word) && !reads_as_statement(&text[end..]) {
                    out.push_str(&text[copied..start]);
                    out.push_str(&form(word));
                    copied = end;
                }
                at = end;
            }
            None => at += text[at..].chars().next().map_or(1, char::len_utf8),
        }
    }
    out.push_str(&text[copied..]);
    out
}

/// A description whose first word is a verb, its verbs made "-ing".
fn running(description: &str) -> Option<String> {
    let text = description.trim_start();
    let lead = &description[..description.len() - text.len()];
    let first = text.split_whitespace().next()?;
    let rest = &text[first.len()..];
    // "Re-run the tests" → "Re-running the tests".
    if let Some((prefix, verb)) = first.split_once('-')
        && PREFIXES.contains(&prefix.to_ascii_lowercase().as_str())
        && looks_like_verb(verb)
    {
        let whole = format!("{prefix}{verb}").to_ascii_lowercase();
        if is_past(&whole) || is_past(&verb.to_ascii_lowercase()) {
            return None;
        }
        let form = match gerund_exception(&whole) {
            Some(form) => form[prefix.len()..].to_owned(),
            None => gerund(verb),
        };
        return Some(format!(
            "{lead}{prefix}-{}{}",
            cased(verb, &form),
            later_clauses(rest, gerund)
        ));
    }
    if !looks_like_verb(first) {
        return None;
    }
    Some(format!(
        "{lead}{}{}",
        cased(first, &gerund(first)),
        later_clauses(rest, gerund)
    ))
}

/// What Claude Code says a call is doing while it runs, from its
/// description: made "-ing" when its first word is a verb Claude Code knows,
/// otherwise the description as it is; spaces run together. None when there
/// is no description.
pub(super) fn doing(description: &str) -> Option<String> {
    let first = description.split_whitespace().next()?;
    let verb = first
        .split_once('-')
        .filter(|(prefix, _)| PREFIXES.contains(&prefix.to_ascii_lowercase().as_str()))
        .map_or(first, |(_, verb)| verb)
        .to_ascii_lowercase();
    let known = VERBS.contains(&verb.as_str())
        || irregular(&verb).is_some()
        || gerund_exception(&verb).is_some();
    let said = if known {
        running(description).unwrap_or_else(|| description.to_owned())
    } else {
        description.to_owned()
    };
    Some(said.split_whitespace().collect::<Vec<_>>().join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_description_reads_as_claude_code_says_it_while_it_runs() {
        let cases = [
            (
                "Wait for emulator boot and check installed app",
                "Waiting for emulator boot and checking installed app",
            ),
            ("Read payload field names", "Reading payload field names"),
            (
                "Run the tests, then fix lint",
                "Running the tests, then fixing lint",
            ),
            ("Commit and push", "Committing and pushing"),
            ("Re-run the build", "Re-running the build"),
            ("Make the APK", "Making the APK"),
            ("Tie up loose ends", "Tie up loose ends"),
            (
                "Check that the build is green",
                "Checking that the build is green",
            ),
            // A later word that only names something stays as it is.
            (
                "Check build and test results",
                "Checking build and testing results",
            ),
            (
                "Check output and read logs",
                "Checking output and read logs",
            ),
            ("Verify check passes", "Verifying check passes"),
            (
                "Build and check isn't flaky",
                "Building and check isn't flaky",
            ),
            ("Emulator boot check", "Emulator boot check"),
            ("  List   files  ", "Listing files"),
        ];
        for (description, said) in cases {
            assert_eq!(doing(description).as_deref(), Some(said), "{description}");
        }
        assert_eq!(doing(""), None);
    }
}
