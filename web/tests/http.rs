//! Ktor's URL decoding, path segments, query and cookie parsing, and the
//! bytes of a whole answer, as the Kotlin server's Ktor gives them.

use std::sync::Arc;

use http::{HeaderMap, HeaderValue};
use muxview_web::api::{self, WebState};
use muxview_web::auth::Auth;
use muxview_web::config::HostConfig;
use muxview_web::hosts::Hosts;
use muxview_web::http::{Handler, Query, Reply, cookie, decode, segments, serve};
use muxview_web::known_hosts::KnownHostsFile;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

mod common;

#[test]
fn decoding_follows_ktor() {
    assert_eq!(decode("%41%42c", false).unwrap(), "ABc");
    assert_eq!(decode("a+b%20", true).unwrap(), "a b ");
    assert_eq!(decode("a+b", false).unwrap(), "a+b");
    assert_eq!(decode("%C3%A9", false).unwrap(), "é");
    assert_eq!(decode("%FF", false).unwrap(), "\u{FFFD}");
    assert_eq!(
        decode("%zz", true).unwrap_err().0,
        "Wrong HEX escape: %zz, in %zz, at 0"
    );
    assert_eq!(
        decode("ab%4", false).unwrap_err().0,
        "Incomplete trailing HEX escape: %4, in ab%4 at 2"
    );
    assert_eq!(
        decode("é%", false).unwrap_err().0,
        "Incomplete trailing HEX escape: %, in é% at 1"
    );
}

#[test]
fn segments_drop_empty_ones_but_keep_a_trailing_slash() {
    let s = |path: &str| segments(path).unwrap();
    assert!(s("/").is_empty());
    assert!(s("").is_empty());
    assert_eq!(s("//"), [""]);
    assert_eq!(s("/api//me"), ["api", "me"]);
    assert_eq!(s("//api/me"), ["api", "me"]);
    assert_eq!(s("/api/me/"), ["api", "me", ""]);
    assert_eq!(s("/l10n%2Fen.json"), ["l10n/en.json"]);
    assert_eq!(s("/a+b%20c"), ["a+b c"]);
    assert!(segments("/ok/%zz").is_err());
}

#[test]
fn query_parameters_parse_as_ktor_parses_them() {
    let query = Query::parse("a=1&A=2&b&=x& c = d+e &%61=3&&e==f").unwrap();
    assert_eq!(query.get("a"), Some("1"));
    assert_eq!(query.all("A").unwrap(), ["1", "2", "3"]);
    assert_eq!(query.get("b"), Some(""));
    assert_eq!(query.all("b").unwrap().len(), 0);
    assert_eq!(query.get("c"), Some("d e"));
    assert_eq!(query.get("e"), Some("=f"));
    assert_eq!(query.get(""), None);
    assert_eq!(Query::parse("a+b=c+d").unwrap().get("a+b"), Some("c d"));
    assert!(Query::parse("x=%zz").is_err());
    assert!(Query::parse("%zz").is_err());
    // A parameter with no name is never decoded.
    assert!(Query::parse("=%zz").is_ok());
    // Ktor reads the first thousand parameters only.
    let many: Vec<String> = (0..1001).map(|k| format!("p{k}=%zz")).collect();
    assert!(Query::parse(&many.join("&")).is_err());
    let mut fine: Vec<String> = (0..1000).map(|k| format!("p{k}=1")).collect();
    fine.push("late=%zz".into());
    let fine = Query::parse(&fine.join("&")).unwrap();
    assert_eq!(fine.get("late"), None);
}

fn cookies(values: &[&str]) -> HeaderMap {
    let mut headers = HeaderMap::new();
    for value in values {
        headers.append("cookie", HeaderValue::from_str(value).unwrap());
    }
    headers
}

#[test]
fn cookies_read_as_ktor_reads_them() {
    let name = Auth::COOKIE;
    let read = |values: &[&str]| cookie(&cookies(values), name);
    assert_eq!(read(&[]).unwrap(), None);
    assert_eq!(
        read(&["a=1; muxview_session=\"abc\"; $Version=1"]).unwrap(),
        Some("abc".into())
    );
    assert_eq!(
        read(&["muxview_session=one", "muxview_session=two"]).unwrap(),
        Some("two".into())
    );
    assert_eq!(
        read(&["muxview_session=a+b%20c; muxview_session=d"]).unwrap(),
        Some("d".into())
    );
    assert_eq!(
        read(&["muxview_session=a+b%20c"]).unwrap(),
        Some("a b c".into())
    );
    assert_eq!(
        read(&["x=1;muxview_session = v ;y"]).unwrap(),
        Some("v ".into())
    );
    assert_eq!(read(&["$muxview_session=v"]).unwrap(), None);
    assert_eq!(
        read(&["muxview_session=%zz"]).unwrap_err().0,
        "Wrong HEX escape: %zz, in %zz, at 0"
    );
}

/// The raw answer to `request`, sent to a server on its own port.
async fn exchange(request: &str) -> String {
    let dir = common::temp_dir("http");
    let mut config = HostConfig::new("box", "Box", "192.0.2.1", "someone");
    config.password = Some("secret".into());
    let hosts = Hosts::new(
        &[config],
        Arc::new(KnownHostsFile::new(dir.join("known_hosts"))),
    );
    let auth = Auth::new("token-for-tests", Some(dir.join("sessions")));
    let state = Arc::new(WebState::new(hosts, auth));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(serve(listener, api::handler(state)));
    let mut stream = TcpStream::connect(address).await.unwrap();
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).await.unwrap();
    String::from_utf8(answer).unwrap()
}

const SECURITY: &str = "X-Content-Type-Options: nosniff\r\n\
Referrer-Policy: no-referrer\r\n\
X-Frame-Options: DENY\r\n\
Content-Security-Policy: default-src 'self'; img-src 'self' data:; style-src 'self'; script-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'\r\n";

#[tokio::test]
async fn answers_carry_ktors_headers_in_its_order() {
    let answer = exchange("GET /api/me HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n").await;
    assert_eq!(
        answer,
        format!(
            "HTTP/1.1 200 OK\r\n{SECURITY}Cache-Control: no-store\r\nContent-Length: 18\r\n\
             Content-Type: application/json\r\nConnection: close\r\n\r\n{{\"signedIn\":false}}"
        )
    );
    let answer = exchange("HEAD /api/hosts HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n").await;
    assert_eq!(
        answer,
        format!("HTTP/1.1 405 Method Not Allowed\r\n{SECURITY}Connection: close\r\n\r\n")
    );
    let answer =
        exchange("POST /x HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Length: 0\r\n\r\n")
            .await;
    assert_eq!(
        answer,
        format!(
            "HTTP/1.1 404 Not Found\r\n{SECURITY}Content-Length: 0\r\nConnection: close\r\n\r\n"
        )
    );
    let answer = exchange(
        "POST /api/logout HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Length: 0\r\n\
         Authorization: Bearer token-for-tests\r\nX-Muxview: 1\r\n\r\n",
    )
    .await;
    assert_eq!(
        answer,
        format!(
            "HTTP/1.1 200 OK\r\n{SECURITY}Set-Cookie: muxview_session=; Max-Age=0; Path=/; HttpOnly; \
             $x-enc=URI_ENCODING\r\nCache-Control: no-store\r\nContent-Length: 18\r\n\
             Content-Type: application/json\r\nConnection: close\r\n\r\n{{\"signedIn\":false}}"
        )
    );
    let answer =
        exchange("GET /api/me?x=%zz HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n").await;
    assert_eq!(
        answer,
        format!(
            "HTTP/1.1 400 Bad Request\r\n{SECURITY}Content-Length: 55\r\n\
             Content-Type: text/plain; charset=UTF-8\r\nConnection: close\r\n\r\nUrl decode failed for query parameters of /api/me?x=%zz"
        )
    );
}

/// A call cut before it could answer ends as Ktor's does: no bytes, and the
/// client reads the end rather than a reset, even with body still to come.
#[tokio::test]
async fn a_cut_call_answers_nothing_and_ends_without_a_reset() {
    let handler: Handler = Arc::new(|_| Box::pin(async { Reply::cut() }));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(serve(listener, handler));
    let body = vec![b'x'; 8 << 20];
    let stream = TcpStream::connect(address).await.unwrap();
    let (mut reader, mut writer) = stream.into_split();
    let sending = tokio::spawn(async move {
        let head = format!(
            "POST /cut HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n",
            body.len()
        );
        writer.write_all(head.as_bytes()).await?;
        writer.write_all(&body).await?;
        writer.shutdown().await
    });
    let mut answer = Vec::new();
    reader.read_to_end(&mut answer).await.unwrap();
    assert!(answer.is_empty());
    sending.await.unwrap().unwrap();
}
