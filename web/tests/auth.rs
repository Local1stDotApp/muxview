//! AuthTest, the sessions file in the Kotlin server's format byte for byte,
//! and the bearer header the golden harness tried.

mod common;

use common::{fixture, fixture_json, temp_dir};
use muxview_web::auth::Auth;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

fn store() -> PathBuf {
    temp_dir("auth").join("sessions")
}

fn clocked(token: &str, store: &Path, clock: &Arc<AtomicI64>) -> Auth {
    let clock = clock.clone();
    Auth::with_clock(
        token,
        Some(store.to_path_buf()),
        Box::new(move || clock.load(Ordering::SeqCst)),
    )
}

#[test]
fn a_sign_in_outlasts_a_restart() {
    let store = store();
    let cookie = Auth::new("correct-horse", Some(store.clone())).sign_in();
    assert!(Auth::new("correct-horse", Some(store)).knows(Some(&cookie)));
}

#[test]
fn signing_out_ends_the_session_for_later_runs_too() {
    let store = store();
    let first = Auth::new("correct-horse", Some(store.clone()));
    let kept = first.sign_in();
    let ended = first.sign_in();
    first.sign_out(Some(&ended));
    assert!(!first.knows(Some(&ended)));
    let second = Auth::new("correct-horse", Some(store));
    assert!(!second.knows(Some(&ended)));
    assert!(second.knows(Some(&kept)));
}

#[test]
fn a_new_token_signs_everyone_out() {
    let store = store();
    let cookie = Auth::new("correct-horse", Some(store.clone())).sign_in();
    assert!(!Auth::new("battery-staple", Some(store.clone())).knows(Some(&cookie)));
    // Back to the old token after a sign-in under the new one: the old sessions are gone.
    Auth::new("battery-staple", Some(store.clone())).sign_in();
    assert!(!Auth::new("correct-horse", Some(store)).knows(Some(&cookie)));
}

#[test]
fn the_store_holds_no_cookie_and_only_its_owner_reads_it() {
    let store = store();
    let cookie = Auth::new("correct-horse", Some(store.clone())).sign_in();
    let text = std::fs::read_to_string(&store).unwrap();
    assert!(!text.contains(&cookie));
    assert!(!text.contains("correct-horse"));
    let mode = std::fs::metadata(&store).unwrap().permissions().mode();
    assert_eq!(mode & 0o400, 0o400);
    assert_eq!(mode & 0o044, 0, "{mode:o}");
}

#[test]
fn a_session_runs_out() {
    let store = store();
    let clock = Arc::new(AtomicI64::new(1_000_000));
    let auth = clocked("correct-horse", &store, &clock);
    let cookie = auth.sign_in();
    clock.fetch_add(Auth::SESSION_MILLIS - 1, Ordering::SeqCst);
    assert!(auth.knows(Some(&cookie)));
    assert!(clocked("correct-horse", &store, &clock).knows(Some(&cookie)));
    clock.fetch_add(2, Ordering::SeqCst);
    assert!(!auth.knows(Some(&cookie)));
    assert!(!clocked("correct-horse", &store, &clock).knows(Some(&cookie)));
}

#[test]
fn a_store_that_cant_be_written_leaves_sign_ins_in_memory() {
    let nowhere = temp_dir("auth").join("missing-folder/sessions");
    let auth = Auth::new("correct-horse", Some(nowhere.clone()));
    let cookie = auth.sign_in();
    assert!(auth.knows(Some(&cookie)));
    assert!(!nowhere.exists());
}

#[test]
fn without_a_store_sign_ins_last_as_long_as_the_server() {
    let auth = Auth::new("correct-horse", None);
    let cookie = auth.sign_in();
    assert!(auth.knows(Some(&cookie)));
    assert!(!Auth::new("correct-horse", None).knows(Some(&cookie)));
}

#[test]
fn a_damaged_store_counts_for_nothing() {
    let store = store();
    std::fs::write(&store, "not a sessions file\n").unwrap();
    let auth = Auth::new("correct-horse", Some(store.clone()));
    assert!(!auth.knows(Some("not")));
    let cookie = auth.sign_in();
    assert!(Auth::new("correct-horse", Some(store)).knows(Some(&cookie)));
}

/// The Kotlin server wrote these files with the same clock: one sign-in at
/// 1 000 000 ms, a second at 2 000 000, then the second signed out.
#[test]
fn the_store_is_written_byte_for_byte_as_the_kotlin_server_writes_it() {
    let facts = fixture_json("sessions.json");
    let store = store();
    let clock = Arc::new(AtomicI64::new(1_000_000));
    let auth = clocked("correct-horse", &store, &clock);
    // The cookies are random; a golden file only holds their hashes, so the
    // golden cookies go in through the Kotlin server's own file.
    std::fs::write(&store, fixture("sessions-two")).unwrap();
    let reader = clocked("correct-horse", &store, &clock);
    let kept = facts.get("kept").unwrap().text();
    let ended = facts.get("ended").unwrap().text();
    assert!(reader.knows(Some(&kept)));
    assert!(reader.knows(Some(&ended)));
    reader.sign_out(Some(&ended));
    assert_eq!(
        std::fs::read_to_string(&store).unwrap(),
        fixture("sessions-after-sign-out")
    );
    assert_eq!(fixture("sessions-after-sign-out"), fixture("sessions-one"));

    // A session written here reads in the format the Kotlin server reads.
    std::fs::remove_file(&store).unwrap();
    let cookie = auth.sign_in();
    let text = std::fs::read_to_string(&store).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0], fixture("sessions-one").lines().next().unwrap());
    let parts: Vec<&str> = lines[1].split(' ').collect();
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[0].len(), 43);
    assert_eq!(parts[1], (1_000_000 + Auth::SESSION_MILLIS).to_string());
    assert!(text.ends_with('\n'));
    assert!(clocked("correct-horse", &store, &clock).knows(Some(&cookie)));
}

/// A hash is the cookie's HMAC under the token: the golden cookie hashes to
/// the golden line.
#[test]
fn a_cookie_hashes_to_the_line_the_kotlin_server_wrote() {
    let facts = fixture_json("sessions.json");
    let store = store();
    let clock = Arc::new(AtomicI64::new(1_000_000));
    std::fs::write(&store, fixture("sessions-one")).unwrap();
    let auth = clocked("correct-horse", &store, &clock);
    assert!(auth.knows(Some(&facts.get("kept").unwrap().text())));
    assert!(!auth.knows(Some(&facts.get("ended").unwrap().text())));
    // Rewritten after a sign-out that changes nothing: the same bytes.
    auth.sign_out(Some("never-signed-in"));
    assert_eq!(
        std::fs::read_to_string(&store).unwrap(),
        fixture("sessions-one")
    );
    // Signing in writes the kept line again, unchanged, before the new one.
    auth.sign_in();
    let text = std::fs::read_to_string(&store).unwrap();
    assert!(text.starts_with(&fixture("sessions-one")));
}

#[test]
fn the_bearer_header_takes_space_around_the_token() {
    let auth = Auth::new("correct-horse", None);
    let rows = fixture_json("bearers.json");
    assert_eq!(rows.as_array().unwrap_or_default().len(), 18);
    for row in rows.as_array().unwrap_or_default() {
        let header = row.get("header").unwrap().text();
        assert_eq!(
            auth.bearer(Some(&header)),
            row.get("accepted").unwrap().as_bool().unwrap_or_default(),
            "{header:?}"
        );
    }
}

#[test]
fn ten_wrong_tries_lock_a_client_out_for_ten_minutes_from_the_first() {
    let clock = Arc::new(AtomicI64::new(5_000_000));
    let c = clock.clone();
    let auth = Auth::with_clock(
        "correct-horse",
        None,
        Box::new(move || c.load(Ordering::SeqCst)),
    );
    for _ in 0..9 {
        auth.failed("192.0.2.7");
        clock.fetch_add(1_000, Ordering::SeqCst);
    }
    assert!(!auth.locked_out("192.0.2.7"));
    auth.failed("192.0.2.7");
    assert!(auth.locked_out("192.0.2.7"));
    assert!(!auth.locked_out("192.0.2.8"));
    // The window began at the first failure, nine seconds before the tenth.
    clock.fetch_add(Auth::LOCKOUT_MILLIS - 9_000, Ordering::SeqCst);
    assert!(auth.locked_out("192.0.2.7"));
    clock.fetch_add(1, Ordering::SeqCst);
    assert!(!auth.locked_out("192.0.2.7"));
    auth.failed("192.0.2.7");
    assert!(!auth.locked_out("192.0.2.7"));
    auth.succeeded("192.0.2.7");
    assert!(!auth.locked_out("192.0.2.7"));
}
