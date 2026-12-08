//! Malformed UTF-8 as the Kotlin server reads it: each case was sent to it,
//! once as an upload's file name (a part header, kotlinx-io's decoder) and
//! once in a body written to a file (Java's decoder, the core's
//! `kt::string_from_utf8`).

use muxview_core::kt;
use muxview_web::utf8;

/// Each case between `<` and `>`, and what each decoder makes of it.
const CASES: &[(&[u8], &str, &str)] = &[
    (b"\xc0\xae", "\u{FFFD}", "\u{FFFD}\u{FFFD}"),
    (b"\xed\xa0\x80", "\u{FFFD}", "\u{FFFD}"),
    (
        b"\xf5\x80\x80\x80",
        "\u{FFFD}",
        "\u{FFFD}\u{FFFD}\u{FFFD}\u{FFFD}",
    ),
    (b"\xe4\xb8A", "\u{FFFD}A", "\u{FFFD}A"),
    (b"\xed\xa0A", "\u{FFFD}A", "\u{FFFD}A"),
    (b"\xe0\x80A", "\u{FFFD}A", "\u{FFFD}\u{FFFD}A"),
    (b"\xf0\x9fA", "\u{FFFD}A", "\u{FFFD}A"),
    (
        b"\xf4\x90\x80\x80",
        "\u{FFFD}",
        "\u{FFFD}\u{FFFD}\u{FFFD}\u{FFFD}",
    ),
    (b"\xf0\x9f\x98\x80", "\u{1F600}", "\u{1F600}"),
    (b"\xc3\xa9", "\u{e9}", "\u{e9}"),
    (b"\x80", "\u{FFFD}", "\u{FFFD}"),
    (b"\xff", "\u{FFFD}", "\u{FFFD}"),
    (b"\xe4\xb8", "\u{FFFD}", "\u{FFFD}"),
    (b"\xf0\x9f\x98", "\u{FFFD}", "\u{FFFD}"),
    (b"\xf0\x9f", "\u{FFFD}", "\u{FFFD}"),
    (b"\xe0\x80", "\u{FFFD}", "\u{FFFD}\u{FFFD}"),
    (b"\xed\xa0", "\u{FFFD}", "\u{FFFD}"),
];

fn framed(bytes: &[u8]) -> Vec<u8> {
    [b"<".as_slice(), bytes, b">"].concat()
}

#[test]
fn a_part_header_counts_each_malformed_sequence_once() {
    for (bytes, kotlinx, _) in CASES {
        assert_eq!(
            format!("<{kotlinx}>"),
            utf8::kotlinx(&framed(bytes)),
            "{bytes:x?}"
        );
    }
}

#[test]
fn a_body_is_read_as_java_reads_it() {
    for (bytes, _, java) in CASES {
        assert_eq!(
            format!("<{java}>"),
            kt::string_from_utf8(&framed(bytes)),
            "{bytes:x?}"
        );
    }
}

/// Checked against a file the Kotlin server read, for Java's side.
#[test]
fn a_sequence_cut_off_at_the_end_is_one_replacement() {
    for bytes in [
        &b"\xe4\xb8"[..],
        b"\xf0\x9f\x98",
        b"\xf0\x9f",
        b"\xf0",
        b"\xc3",
        b"\xed\xa0",
    ] {
        assert_eq!(
            "a\u{FFFD}",
            kt::string_from_utf8(&[b"a", bytes].concat()),
            "{bytes:x?}"
        );
        assert_eq!(
            "a\u{FFFD}",
            utf8::kotlinx(&[b"a", bytes].concat()),
            "{bytes:x?}"
        );
    }
    // E0 80 can start no three-byte form, so Java replaces each byte.
    assert_eq!("a\u{FFFD}\u{FFFD}", kt::string_from_utf8(b"a\xe0\x80"));
    assert_eq!("a\u{FFFD}", utf8::kotlinx(b"a\xe0\x80"));
}

#[test]
fn well_formed_text_comes_back_as_it_was() {
    let text = "Plain words, 截图, café and 🙂";
    assert_eq!(text, kt::string_from_utf8(text.as_bytes()));
    assert_eq!(text, utf8::kotlinx(text.as_bytes()));
}
