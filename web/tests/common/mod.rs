//! What the tests share: fixtures, made-up keys and folders of their own.

#![allow(dead_code)]

use muxview_core::json::{Json, JsonVal};
use russh::keys::PublicKey;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

pub fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

pub fn fixture(name: &str) -> String {
    std::fs::read_to_string(fixture_path(name)).expect("fixture")
}

pub fn fixture_json(name: &str) -> JsonVal {
    Json::parse(&fixture(name)).expect("fixture JSON")
}

/// One of the made-up public keys the golden files were written with.
pub fn key(name: &str) -> PublicKey {
    PublicKey::from_openssh(fixture(&format!("keys/{name}.pub")).trim()).expect("key")
}

/// A new empty folder for one test.
pub fn temp_dir(tag: &str) -> PathBuf {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "muxview-web-{tag}-{}-{}",
        std::process::id(),
        COUNT.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}
