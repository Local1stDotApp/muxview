//! The Kotlin server's `AttachmentsTest`, and Ktor's multipart reader as the
//! uploads see it: the cases are ones the Kotlin server was sent, with what
//! it did.

use std::collections::VecDeque;
use std::convert::Infallible;
use std::pin::Pin;
use std::task::{Context, Poll};

use bytes::Bytes;
use http_body::Frame;
use muxview_web::attachments::Uploads;
use muxview_web::header_values::{self, ContentType};
use muxview_web::multipart::{self, Cut, Multipart};

/// A name's UTF-8 bytes as the multipart header hands them over: one character a byte.
fn as_sent(name: &str) -> String {
    name.bytes().map(char::from).collect()
}

#[test]
fn names_come_back_as_typed() {
    assert_eq!("notes.txt", Uploads::name(Some("notes.txt")));
    assert_eq!("截图 一.png", Uploads::name(Some(&as_sent("截图 一.png"))));
    assert_eq!(
        "Café menu.pdf",
        Uploads::name(Some(&as_sent("Café menu.pdf")))
    );
    // Already whole, or not UTF-8 at all: left as it came.
    assert_eq!("截图.png", Uploads::name(Some("截图.png")));
    assert_eq!("café.txt", Uploads::name(Some("café.txt")));
}

#[test]
fn a_file_without_a_name_is_a_paste() {
    assert_eq!("paste", Uploads::name(None));
    assert_eq!("paste", Uploads::name(Some("   ")));
    assert_eq!("image.png", Uploads::name(Some("  image.png ")));
}

/// A body that arrives `size` bytes at a time.
struct Chunks(VecDeque<Bytes>);

impl Chunks {
    fn new(body: &[u8], size: usize) -> Chunks {
        Chunks(
            body.chunks(size.max(1))
                .map(Bytes::copy_from_slice)
                .collect(),
        )
    }
}

impl http_body::Body for Chunks {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        self: Pin<&mut Self>,
        _: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        Poll::Ready(
            self.get_mut()
                .0
                .pop_front()
                .map(|data| Ok(Frame::data(data))),
        )
    }
}

type Parts = Vec<(Vec<(String, String)>, Vec<u8>)>;

/// Every part and its whole body, read in chunks of each size in turn; all
/// must agree.
async fn parts(body: &[u8]) -> Result<Parts, Cut> {
    let mut answers = Vec::new();
    for size in [1, 2, 3, 7, 64, body.len()] {
        let boundary = multipart::boundary("multipart/form-data; boundary=XyZ").unwrap();
        let mut reader = Multipart::new(Chunks::new(body, size), boundary, 1 << 20);
        let read = async {
            let mut parts = Vec::new();
            while let Some(part) = reader.next_part().await? {
                let body = reader.read(usize::MAX).await?;
                parts.push((part.headers, body));
            }
            Ok(parts)
        }
        .await;
        answers.push(read);
    }
    let first = answers[0].clone();
    for answer in &answers {
        assert_eq!(&first, answer);
    }
    first
}

fn file(name: &str, content: &[u8]) -> Vec<u8> {
    [
        b"--XyZ\r\nContent-Disposition: form-data; name=\"file\"; filename=\"",
        name.as_bytes(),
        b"\"\r\n\r\n",
        content,
        b"\r\n",
    ]
    .concat()
}

fn disposition(name: &str) -> (String, String) {
    (
        "Content-Disposition".to_string(),
        format!("form-data; name=\"file\"; filename=\"{name}\""),
    )
}

#[tokio::test]
async fn parts_come_with_their_headers_and_bodies() {
    let body = [
        file("a.txt", b"one"),
        file("b.txt", b"two\r\n--Xy"),
        b"--XyZ--\r\n".to_vec(),
    ]
    .concat();
    assert_eq!(
        Ok(vec![
            (vec![disposition("a.txt")], b"one".to_vec()),
            (vec![disposition("b.txt")], b"two\r\n--Xy".to_vec()),
        ]),
        parts(&body).await
    );
}

#[tokio::test]
async fn what_comes_before_the_first_boundary_and_after_the_last_is_dropped() {
    let body = [
        b"some preamble\r\n".as_slice(),
        &file("a.txt", b"hello"),
        b"--XyZ--\r\ntrailing words",
    ]
    .concat();
    assert_eq!(
        Ok(vec![(vec![disposition("a.txt")], b"hello".to_vec())]),
        parts(&body).await
    );
    // A preamble of 8190 bytes passes; one over 8193 stops the reader.
    let near = [vec![b'p'; 8188], b"\r\n".to_vec(), file("a.txt", b"x")].concat();
    assert_eq!(1, parts(&near).await.unwrap().len());
    let over = [vec![b'p'; 8200], b"\r\n".to_vec(), file("a.txt", b"x")].concat();
    assert!(parts(&over).await.is_err());
}

#[tokio::test]
async fn a_body_that_stops_early_ends_the_part_where_it_stops() {
    // No closing boundary: the line break before it is the file's.
    assert_eq!(
        b"hello\r\n".to_vec(),
        parts(&file("a.txt", b"hello")).await.unwrap()[0].1
    );
    let cut = b"--XyZ\r\nContent-Disposition: form-data; filename=\"a.txt\"\r\n\r\nhello\r\n--Xy";
    assert_eq!(b"hello\r\n--Xy".to_vec(), parts(cut).await.unwrap()[0].1);
    // Nothing after the first boundary: no parts.
    assert_eq!(Ok(vec![]), parts(b"--XyZ").await);
    assert_eq!(Ok(vec![]), parts(b"--XyZ--").await);
    assert_eq!(Ok(vec![]), parts(b"").await);
}

#[tokio::test]
async fn an_empty_part_is_skipped_and_one_without_headers_has_none() {
    let body = [
        b"--XyZ\r\n".as_slice(),
        &file("a.txt", b"x"),
        b"--XyZ--\r\n",
    ]
    .concat();
    assert_eq!(1, parts(&body).await.unwrap().len());
    let bare = b"--XyZ\r\n\r\nhello\r\n--XyZ--\r\n";
    assert_eq!(Ok(vec![(vec![], b"hello".to_vec())]), parts(bare).await);
    // Lines may end at LF alone: here the headers end at once.
    let lf = b"--XyZ\nContent-Disposition: form-data; filename=\"lf.txt\"\n\nhello\r\n--XyZ--\r\n";
    let read = parts(lf).await.unwrap();
    assert_eq!(Vec::<(String, String)>::new(), read[0].0);
    assert!(read[0].1.starts_with(b"Content-Disposition"));
}

#[tokio::test]
async fn a_part_with_a_length_takes_that_many_bytes() {
    let exact = b"--XyZ\r\nContent-Length: 5\r\n\r\nhello\r\n--XyZ--\r\n";
    assert_eq!(b"hello".to_vec(), parts(exact).await.unwrap()[0].1);
    let past_end = b"--XyZ\r\nContent-Length: 50\r\n\r\nhello";
    assert_eq!(b"hello".to_vec(), parts(past_end).await.unwrap()[0].1);
    // What follows a short length is read as the next part's headers.
    let short = b"--XyZ\r\nContent-Length: 3\r\n\r\nhello\r\n--XyZ--\r\n";
    assert!(parts(short).await.is_err());
    for length in [
        "5x",
        "-1",
        "999999999999",
        "9999999999999999999",
        "12345678901234567890",
    ] {
        let body = format!("--XyZ\r\nContent-Length: {length}\r\n\r\nhello\r\n--XyZ--\r\n");
        assert!(parts(body.as_bytes()).await.is_err(), "{length}");
    }
}

#[tokio::test]
async fn headers_ktor_cannot_parse_stop_the_reader() {
    let bad = [
        "Bad-Header",
        " folded",
        ": value",
        "Bad Header: x",
        "X-A: a\rb",
        "Host: example.com:",
        "Host: a/b",
    ];
    for line in bad {
        let body = format!(
            "--XyZ\r\nContent-Disposition: form-data; filename=\"a.txt\"\r\n{line}\r\n\r\nhello\r\n--XyZ--\r\n"
        );
        assert!(parts(body.as_bytes()).await.is_err(), "{line:?}");
    }
    // The body ends inside the headers.
    assert!(parts(b"--XyZ\r\nContent-Disp").await.is_err());
    assert!(
        parts(b"--XyZ\r\nContent-Disposition: form-data\r\n")
            .await
            .is_err()
    );
    assert!(parts(b"--XyZ\r\n").await.is_err());
    // Anything but a line break after a boundary.
    assert!(
        parts(b"--XyZabc\r\nX: y\r\n\r\nhello\r\n--XyZ--\r\n")
            .await
            .is_err()
    );
    assert!(
        parts(b"--XyZ  \r\nX: y\r\n\r\nhello\r\n--XyZ--\r\n")
            .await
            .is_err()
    );
}

#[tokio::test]
async fn a_header_line_may_hold_up_to_8191_characters() {
    let line =
        |value: &str| format!("--XyZ\r\nX-A: {value}\r\n\r\nhello\r\n--XyZ--\r\n").into_bytes();
    assert!(parts(&line(&"a".repeat(8186))).await.is_ok());
    assert!(parts(&line(&"a".repeat(8187))).await.is_err());
    assert!(parts(&line(&"a".repeat(8200))).await.is_err());
    // Counted in characters, read up to 8192 bytes.
    assert!(parts(&line(&"é".repeat(4093))).await.is_ok());
}

#[tokio::test]
async fn part_header_names_and_values_are_read_as_ktor_reads_them() {
    let body = b"--XyZ\r\ncontent-disposition: \tform-data; filename=\"low.txt\" \t\r\nX-Caf\xc3\xa9:  caf\xe9 \r\n\r\nx\r\n--XyZ--\r\n";
    let read = parts(body).await.unwrap();
    assert_eq!(
        vec![
            (
                "content-disposition".to_string(),
                "form-data; filename=\"low.txt\"".to_string()
            ),
            ("X-Café".to_string(), "caf\u{FFFD}".to_string()),
        ],
        read[0].0
    );
}

#[test]
fn the_boundary_is_found_as_ktor_finds_it() {
    let found = |content_type: &str| {
        multipart::boundary(content_type)
            .map(|bytes| String::from_utf8(bytes[4..].to_vec()).unwrap())
    };
    assert_eq!(
        Ok("XyZ".to_string()),
        found("MULTIPART/FORM-DATA; BOUNDARY=XyZ")
    );
    assert_eq!(
        Ok("a b;c".to_string()),
        found("multipart/form-data; boundary=\"a b;c\"")
    );
    assert_eq!(
        Ok("a\"b".to_string()),
        found("multipart/form-data; boundary=\"a\\\"b\"")
    );
    assert_eq!(
        Ok("XyZ".to_string()),
        found("multipart/form-data; charset=utf-8; boundary=XyZ")
    );
    assert_eq!(
        Ok("XyZ".to_string()),
        found("multipart/form-data;   boundary=  XyZ  ; x=y")
    );
    assert_eq!(
        Ok("XyZ".to_string()),
        found("multipart/form-data; xboundary=nope; boundary=XyZ")
    );
    assert_eq!(
        Ok("XyZ".to_string()),
        found("multipart/form-data; x=\"; boundary=nope\"; boundary=XyZ")
    );
    assert_eq!(
        Ok("b".repeat(70)),
        found(&format!("multipart/form-data; boundary={}", "b".repeat(70)))
    );
    let failed = |message: &str| Err(message.to_string());
    assert_eq!(
        failed("Failed to parse multipart: Content-Type's boundary parameter is missing"),
        found("multipart/form-data")
    );
    assert_eq!(
        failed("Empty multipart boundary is not allowed"),
        found("multipart/form-data; boundary=")
    );
    assert_eq!(
        failed("Empty multipart boundary is not allowed"),
        found("multipart/form-data; boundary=\"\"")
    );
    assert_eq!(
        failed("Failed to parse multipart: boundary shouldn't be longer than 70 characters"),
        found(&format!("multipart/form-data; boundary={}", "b".repeat(71)))
    );
    assert_eq!(
        failed("Failed to parse multipart: wrong boundary byte 0xe9 - should be 7bit character"),
        found("multipart/form-data; boundary=é")
    );
    assert_eq!(
        failed("Failed to parse multipart: wrong boundary byte 0xfffd - should be 7bit character"),
        found("multipart/form-data; boundary=a\u{FFFD}")
    );
}

#[test]
fn a_disposition_is_read_as_ktor_reads_it() {
    let filename = |value: &str| {
        header_values::parse(value)
            .pop()
            .and_then(|item| header_values::parameter(&item.params, "filename").map(str::to_string))
    };
    assert_eq!(
        Some("a\"b.txt".to_string()),
        filename(r#"form-data; name="f"; filename="a\"b.txt""#)
    );
    assert_eq!(
        Some("a\"b\".txt".to_string()),
        filename(r#"form-data; name="f"; filename="a"b".txt""#)
    );
    assert_eq!(
        Some("\"abc".to_string()),
        filename(r#"form-data; name="f"; filename="abc"#)
    );
    assert_eq!(
        None,
        filename("form-data; name=\"f\"; filename*=UTF-8''%E6%88%AA.png")
    );
    assert_eq!(
        Some("y.png".to_string()),
        filename("form-data; filename*=UTF-8''x.png; filename=\"y.png\"")
    );
    assert_eq!(
        Some("up.txt".to_string()),
        filename("form-data; FILENAME=up.txt")
    );
    assert_eq!(
        Some("b.txt".to_string()),
        filename("form-data; name=a, attachment; filename=b.txt")
    );
    assert_eq!(None, filename("form-data; filename=a.txt, attachment"));
    assert_eq!(
        Some("plain name.txt".to_string()),
        filename("form-data; filename=plain name.txt ; x=y")
    );
    assert_eq!(
        Some("sp.txt".to_string()),
        filename("form-data; filename=\"sp.txt\"   ; name=f")
    );
    assert_eq!(Some(String::new()), filename("form-data; name=f; filename"));
    assert_eq!(
        Some(String::new()),
        filename("form-data; name=f; filename=")
    );
    assert!(header_values::parse("").is_empty());
}

#[test]
fn a_content_type_is_read_as_ktor_reads_it() {
    let any = Ok(ContentType::any());
    assert_eq!(any, ContentType::parse("   "));
    assert_eq!(any, ContentType::parse("*"));
    let bad = |value: &str| Err(format!("Bad Content-Type format: {value}"));
    for value in [
        "multipart",
        "/form-data",
        "multi part/form-data; boundary=XyZ",
        "multipart/form-data/x",
    ] {
        assert_eq!(bad(value), ContentType::parse(value));
    }
    let listed = ContentType::parse("text/plain, multipart/form-data; boundary=XyZ").unwrap();
    assert!(listed.is("multipart", "form-data"));
    assert_eq!("multipart/form-data; boundary=XyZ", listed.to_string());
    let quoted = ContentType::parse("multipart/form-data; boundary=\"a b;c\"; x=").unwrap();
    assert_eq!(
        "multipart/form-data; boundary=\"a b;c\"; x=\"\"",
        quoted.to_string()
    );
    assert!(
        !ContentType::parse("multipart/form-data, text/plain")
            .unwrap()
            .is("multipart", "form-data")
    );
}
