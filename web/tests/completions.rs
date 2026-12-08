//! Port of CompletionsTest.kt: a word typed on is looked up in the listing
//! made for the word before it, while that listing is fresh.

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

use muxview_web::completions::{Completions, LIST_MS};

struct Fixture {
    clock: Arc<AtomicI64>,
    completions: Completions,
    asked: Mutex<Vec<String>>,
}

const PATHS: [&str; 4] = [
    "src/main.ts",
    "src/components/Button.tsx",
    "README.md",
    "docs/guide.md",
];

impl Fixture {
    fn new() -> Fixture {
        let clock = Arc::new(AtomicI64::new(0));
        let read = clock.clone();
        Fixture {
            clock,
            completions: Completions::with_clock(Box::new(move || read.load(Ordering::SeqCst))),
            asked: Mutex::new(Vec::new()),
        }
    }

    /// The paths that hold the query's letters in order, as a server lists them.
    fn list(&self, query: &str) -> muxview_core::Result<Vec<String>> {
        self.asked.lock().unwrap().push(query.to_string());
        Ok(PATHS
            .iter()
            .filter(|path| {
                let path = path.to_lowercase();
                let mut at = 0;
                query
                    .to_lowercase()
                    .chars()
                    .all(|c| match path[at..].find(c) {
                        Some(found) => {
                            at += found + c.len_utf8();
                            true
                        }
                        None => false,
                    })
            })
            .map(|path| path.to_string())
            .collect())
    }

    fn files(&self, query: &str) -> Vec<String> {
        self.completions
            .files("desk|/code", query, |query| self.list(query))
            .unwrap()
    }

    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

#[test]
#[ignore = "needs agent_completion"]
fn a_word_typed_on_is_looked_up_in_the_listing_before() {
    let fixture = Fixture::new();
    assert_eq!(
        fixture.files("s"),
        ["src/main.ts", "src/components/Button.tsx", "docs/guide.md"]
    );
    assert_eq!(fixture.files("sbt"), ["src/components/Button.tsx"]);
    assert_eq!(fixture.files("sBT"), ["src/components/Button.tsx"]);
    assert_eq!(fixture.asked(), ["s"]);
    // A word that is not the last one typed on asks again, and so does one
    // after a while.
    fixture.files("doc");
    fixture.clock.fetch_add(LIST_MS, Ordering::SeqCst);
    fixture.files("docs");
    assert_eq!(fixture.asked(), ["s", "doc", "docs"]);
}

#[test]
#[ignore = "needs agent_completion"]
fn the_folder_itself_is_never_reused_for_a_search() {
    let fixture = Fixture::new();
    fixture.files("");
    fixture.files("s");
    assert_eq!(fixture.asked(), ["", "s"]);
}

#[test]
#[ignore = "needs agent_completion"]
fn a_listing_cut_short_is_not_filtered_further() {
    let fixture = Fixture::new();
    let many: Vec<String> = (0..3000).map(|k| format!("f{k}.txt")).collect();
    let asked = Mutex::new(Vec::new());
    fixture
        .completions
        .files("desk|/code", "f", |query| {
            asked.lock().unwrap().push(query.to_string());
            Ok(many.clone())
        })
        .unwrap();
    fixture
        .completions
        .files("desk|/code", "f1", |query| {
            asked.lock().unwrap().push(query.to_string());
            Ok(many.iter().filter(|p| p.contains('1')).cloned().collect())
        })
        .unwrap();
    assert_eq!(*asked.lock().unwrap(), ["f", "f1"]);
}
