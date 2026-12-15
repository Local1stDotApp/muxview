//! Port of `AgentAttachmentsTest.kt`.

use muxview_core::prelude::*;

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| item.to_string()).collect()
}

#[test]
fn claude_gets_a_mention_and_codex_the_path() {
    assert_eq!(
        "@/tmp/xfiles-ab-a.jpg",
        AgentAttachments::reference("/tmp/xfiles-ab-a.jpg", AgentKind::Claude)
    );
    assert_eq!(
        "/tmp/xfiles-ab-a.jpg",
        AgentAttachments::reference("/tmp/xfiles-ab-a.jpg", AgentKind::Codex)
    );
    assert_eq!(
        "@\"/home/a b/x.jpg\"",
        AgentAttachments::reference("/home/a b/x.jpg", AgentKind::Claude)
    );
}

#[test]
fn remote_names_have_no_blanks() {
    assert_eq!(
        "Screen_Shot_2026.png",
        AgentAttachments::remote_name("Screen Shot 2026.png")
    );
    assert_eq!("a_b.pdf", AgentAttachments::remote_name("dir/a\tb.pdf"));
    assert_eq!("paste", AgentAttachments::remote_name(".."));
    assert_eq!(
        vec!["/tmp/xfiles-t0-My_Photo.heic"],
        AgentAttachments::plan("/tmp", &strings(&["My Photo.heic"]), "t0")
    );
}

#[test]
fn two_files_with_one_name_get_two_paths() {
    let paths = AgentAttachments::plan("/home/dev/", &strings(&["a.png", "a.png"]), "t0");
    assert_eq!(
        vec!["/home/dev/xfiles-t0-0-a.png", "/home/dev/xfiles-t0-1-a.png"],
        paths
    );
    assert_ne!(paths[0], paths[1]);
}

#[test]
fn an_inserted_reference_stands_apart_from_the_words() {
    // Kotlin's defaults put the reference at the end: start = the text's
    // length, end = start.
    assert_eq!(
        ("look @/t/a.jpg at this".to_string(), 14),
        AgentAttachments::inserting("@/t/a.jpg", "look at this", 4, 4)
    );
    assert_eq!(
        "what is @/t/a.jpg ",
        AgentAttachments::inserting("@/t/a.jpg", "what is ", 8, 8).0
    );
    assert_eq!(
        "@/t/a.jpg ",
        AgentAttachments::inserting("@/t/a.jpg", "", 0, 0).0
    );
    assert_eq!(
        "a @/t/a.jpg b",
        AgentAttachments::inserting("@/t/a.jpg", "a XX b", 2, 4).0
    );
    assert_eq!(
        "ab @/t/a.jpg ",
        AgentAttachments::inserting("@/t/a.jpg", "ab", 9, 12).0
    );
}

/// Not in the Kotlin tests, whose token is the JVM's `UUID.randomUUID()`:
/// the Rust one is a random version 4 UUID's 32 hex digits too, a new one
/// each time.
#[test]
fn a_token_is_a_random_uuids_hex_digits() {
    let token = AgentAttachments::token();
    assert_eq!(32, token.len(), "{token}");
    assert!(
        token
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()),
        "{token}"
    );
    assert_eq!(Some('4'), token.chars().nth(12), "{token}");
    assert!(
        matches!(token.chars().nth(16), Some('8' | '9' | 'a' | 'b')),
        "{token}"
    );
    assert_ne!(token, AgentAttachments::token());
}

#[test]
fn a_long_name_fits_the_servers_limit_and_keeps_its_extension() {
    let token = "0123456789abcdef0123456789abcdef";
    // 200 characters of three bytes each: far past the 255 bytes most file
    // systems take for a name.
    let long = format!("{}.png", "截图".repeat(100));
    let paths = AgentAttachments::plan("/tmp", &[long.clone(), long], token);
    for path in &paths {
        let name = path.strip_prefix("/tmp/").expect("in the folder");
        assert!(name.len() <= 255, "{} bytes: {name}", name.len());
        assert!(name.starts_with(&format!("xfiles-{token}-")), "{name}");
        assert!(name.ends_with(".png"), "{name}");
    }
    // Two of the same name still get two paths once cut.
    assert_ne!(paths[0], paths[1]);
    // A short name is left as it is.
    assert_eq!(
        vec![format!("/tmp/xfiles-{token}-截图.png")],
        AgentAttachments::plan("/tmp", &strings(&["截图.png"]), token)
    );
}
