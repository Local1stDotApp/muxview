//! Port of ApiTest.kt: signing in, the cookie and bearer token, the lockout
//! and the headers every answer carries, over HTTP against a server on its
//! own port.

mod common;

use std::net::SocketAddr;
use std::sync::Arc;

use muxview_web::api::{self, WebState};
use muxview_web::auth::Auth;
use muxview_web::config::HostConfig;
use muxview_web::hosts::Hosts;
use muxview_web::http::serve;
use muxview_web::known_hosts::KnownHostsFile;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const TOKEN: &str = "correct-horse";

/// A server whose one host nothing listens on: these calls never reach it.
async fn start() -> SocketAddr {
    let mut host = HostConfig::new("desk", "Desk", "127.0.0.1", "sam");
    host.port = 1;
    host.password = Some("x".into());
    let known = KnownHostsFile::new(common::temp_dir("api").join("known_hosts"));
    let state = WebState::new(Hosts::new(&[host], Arc::new(known)), Auth::new(TOKEN, None));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(serve(listener, api::handler(Arc::new(state))));
    address
}

struct Answer {
    status: u16,
    headers: Vec<(String, String)>,
    body: String,
}

impl Answer {
    fn header(&self, name: &str) -> String {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.clone())
            .unwrap_or_default()
    }
}

/// One request on a connection of its own; a body goes as Ktor's client
/// sends a string.
async fn call(
    address: SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Option<&str>,
) -> Answer {
    let mut request =
        format!("{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n");
    for (name, value) in headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    if let Some(body) = body {
        request.push_str(&format!(
            "Content-Type: text/plain; charset=UTF-8\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        ));
    } else {
        request.push_str("\r\n");
    }
    let mut stream = TcpStream::connect(address).await.unwrap();
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).await.unwrap();
    let answer = String::from_utf8(answer).unwrap();
    let (head, body) = answer.split_once("\r\n\r\n").unwrap();
    let mut lines = head.split("\r\n");
    let status = lines
        .next()
        .unwrap()
        .split(' ')
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    let headers = lines
        .filter_map(|line| line.split_once(": "))
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect();
    Answer {
        status,
        headers,
        body: body.to_string(),
    }
}

fn sign_in_body(token: &str) -> String {
    format!(r#"{{"token":"{token}"}}"#)
}

async fn sign_in(address: SocketAddr, extra: &[(&str, &str)]) -> Answer {
    let mut headers = vec![("X-Muxview", "1")];
    headers.extend_from_slice(extra);
    call(
        address,
        "POST",
        "/api/login",
        &headers,
        Some(&sign_in_body(TOKEN)),
    )
    .await
}

fn bearer(token: &str) -> String {
    format!("Bearer {token}")
}

#[tokio::test]
async fn nothing_answers_before_signing_in() {
    let address = start().await;
    let answer = call(address, "GET", "/api/hosts", &[], None).await;
    assert_eq!(401, answer.status);
    assert!(answer.body.contains("signed_out"));
}

#[tokio::test]
async fn signing_in_gives_a_cookie_only_this_site_sends() {
    let address = start().await;
    let body = sign_in_body(TOKEN);
    assert_eq!(
        403,
        call(address, "POST", "/api/login", &[], Some(&body))
            .await
            .status
    );
    let wrong = sign_in_body("nope");
    let headers = [("X-Muxview", "1")];
    assert_eq!(
        401,
        call(address, "POST", "/api/login", &headers, Some(&wrong))
            .await
            .status
    );
    let right = sign_in(address, &[]).await;
    assert_eq!(200, right.status);
    let cookie = right.header("Set-Cookie");
    assert!(cookie.starts_with("muxview_session="), "{cookie}");
    assert!(cookie.contains("HttpOnly"), "{cookie}");
    assert!(cookie.contains("SameSite=Strict"), "{cookie}");

    let session = cookie.split(';').next().unwrap();
    let hosts = call(address, "GET", "/api/hosts", &[("Cookie", session)], None).await;
    assert_eq!(200, hosts.status);
    assert_eq!(
        r#"{"hosts":[{"id":"desk","name":"Desk","herdr":true}]}"#,
        hosts.body
    );
}

#[tokio::test]
async fn behind_a_proxy_that_ends_tls_the_cookie_travels_only_over_https() {
    let address = start().await;
    let cookie = |headers: &'static [(&'static str, &'static str)]| async move {
        sign_in(address, headers).await.header("Set-Cookie")
    };
    assert!(
        cookie(&[("X-Forwarded-Proto", "https")])
            .await
            .contains("Secure")
    );
    assert!(
        cookie(&[("Forwarded", "for=10.0.0.2;proto=https")])
            .await
            .contains("Secure")
    );
    assert!(!cookie(&[]).await.contains("Secure"));
}

#[tokio::test]
async fn a_change_needs_the_header_another_site_cannot_send() {
    let address = start().await;
    let answer = call(
        address,
        "POST",
        "/api/hosts/desk/agents/claude/sessions/abc/send",
        &[("Authorization", &bearer(TOKEN))],
        Some(r#"{"text":"hello"}"#),
    )
    .await;
    assert_eq!(403, answer.status);
}

#[tokio::test]
async fn the_token_also_works_as_a_bearer_for_scripts() {
    let address = start().await;
    let right = bearer(TOKEN);
    let wrong = bearer("wrong");
    assert_eq!(
        200,
        call(
            address,
            "GET",
            "/api/hosts",
            &[("Authorization", &right)],
            None
        )
        .await
        .status
    );
    assert_eq!(
        401,
        call(
            address,
            "GET",
            "/api/hosts",
            &[("Authorization", &wrong)],
            None
        )
        .await
        .status
    );
}

#[tokio::test]
async fn wrong_bearer_tokens_count_towards_the_lockout() {
    let address = start().await;
    for guess in 0..9 {
        let wrong = bearer(&format!("guess-{guess}"));
        assert_eq!(
            401,
            call(
                address,
                "GET",
                "/api/hosts",
                &[("Authorization", &wrong)],
                None
            )
            .await
            .status
        );
    }
    // The tenth wrong guess locks the client out, the right token included.
    let tenth = bearer("guess-9");
    assert_eq!(
        401,
        call(
            address,
            "GET",
            "/api/hosts",
            &[("Authorization", &tenth)],
            None
        )
        .await
        .status
    );
    let right = bearer(TOKEN);
    assert_eq!(
        429,
        call(
            address,
            "GET",
            "/api/hosts",
            &[("Authorization", &right)],
            None
        )
        .await
        .status
    );
    assert_eq!(429, sign_in(address, &[]).await.status);
}

#[tokio::test]
async fn pages_may_not_load_anything_from_elsewhere() {
    let address = start().await;
    let answer = call(address, "GET", "/api/me", &[], None).await;
    assert!(
        answer
            .header("Content-Security-Policy")
            .starts_with("default-src 'self'")
    );
    assert_eq!("nosniff", answer.header("X-Content-Type-Options"));
    assert_eq!("DENY", answer.header("X-Frame-Options"));
}

#[tokio::test]
async fn an_unknown_host_is_not_found() {
    let address = start().await;
    let right = bearer(TOKEN);
    let answer = call(
        address,
        "GET",
        "/api/hosts/lab/agents",
        &[("Authorization", &right)],
        None,
    )
    .await;
    assert_eq!(404, answer.status);
}

#[tokio::test]
async fn completion_asks_for_a_command_or_a_file() {
    let address = start().await;
    let path = "/api/hosts/desk/agents/claude/sessions/abc/complete";
    let signed_out = call(
        address,
        "GET",
        &format!("{path}?type=command&word=mo"),
        &[],
        None,
    )
    .await;
    assert_eq!(401, signed_out.status);
    let cookie = sign_in(address, &[]).await.header("Set-Cookie");
    let session = cookie.split(';').next().unwrap();
    let wrong = call(
        address,
        "GET",
        &format!("{path}?type=folder&word=x"),
        &[("Cookie", session)],
        None,
    )
    .await;
    assert_eq!(400, wrong.status);
    assert!(wrong.body.contains("Complete a command or a file"));
}

#[tokio::test]
async fn folders_need_a_sign_in_a_known_host_and_the_header_to_make_one() {
    let address = start().await;
    let right = bearer(TOKEN);
    let path = "/api/hosts/desk/agents/claude/folders";
    let body = r#"{"parent":"/home/dev","name":"garden"}"#;
    // Making one changes the host, so another site can't ask for it.
    let elsewhere = call(
        address,
        "POST",
        path,
        &[("Authorization", &right)],
        Some(body),
    )
    .await;
    assert_eq!(403, elsewhere.status);
    let signed_out = call(address, "GET", path, &[], None).await;
    assert_eq!(401, signed_out.status);
    let unknown = call(
        address,
        "GET",
        "/api/hosts/lab/agents/claude/folders?path=/home",
        &[("Authorization", &right)],
        None,
    )
    .await;
    assert_eq!(404, unknown.status);
}

#[tokio::test]
async fn going_back_to_a_session_needs_a_sign_in_a_known_host_and_the_header() {
    let address = start().await;
    let path = |host: &str| format!("/api/hosts/{host}/agents/claude/sessions/beans/resume");
    let bearer = bearer(TOKEN);
    let signed = ("Authorization", bearer.as_str());
    let body = Some(r#"{"stream":"s","session":"peas"}"#);
    for method in ["GET", "POST"] {
        let sent = body.filter(|_| method == "POST");
        let answer = call(address, method, &path("desk"), &[], sent).await;
        assert_eq!(401, answer.status, "{method}");
        let headers = [signed, ("X-Muxview", "1")];
        let answer = call(address, method, &path("barn"), &headers, sent).await;
        assert_eq!(404, answer.status, "{method}");
    }
    let session = sign_in(address, &[]).await;
    let cookie = session.header("set-cookie");
    let cookie = cookie.split(';').next().unwrap_or("").to_string();
    let answer = call(address, "POST", &path("desk"), &[("Cookie", &cookie)], body).await;
    assert_eq!(403, answer.status);
}
