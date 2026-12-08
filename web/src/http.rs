//! HTTP as the Kotlin server's Ktor answers it.
//!
//! The page and scripts see Ktor's quirks, and the port keeps the contract
//! exact, so this module reproduces them instead of using a router crate:
//! empty path segments are dropped while a trailing slash is a segment of its
//! own, a whole path or query that doesn't decode is a 400 with Ktor's words,
//! a query parameter shadows a path parameter of the same name, and cookies
//! are read with Ktor's pattern. hyper writes the answer with title-case
//! header names and no `Date` header, as Ktor's CIO engine does.

use std::convert::Infallible;
use std::future::Future;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};
use std::task::{Context, Poll};
use std::time::Duration;

use bytes::Bytes;
use http::header::{CACHE_CONTROL, CONTENT_LENGTH, CONTENT_TYPE, SET_COOKIE, TRANSFER_ENCODING};
use http::{HeaderMap, HeaderName, HeaderValue, Method, Response, StatusCode};
use http_body::{Frame, SizeHint};
use http_body_util::BodyExt;
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::TokioIo;
use muxview_core::json::{Json, ToJson};
use muxview_core::kt;
use regex::Regex;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

use crate::utf8;

/// The headers every answer carries first, in the order the Kotlin server
/// sets them.
const SECURITY_HEADERS: [(&str, &str); 4] = [
    ("x-content-type-options", "nosniff"),
    ("referrer-policy", "no-referrer"),
    ("x-frame-options", "DENY"),
    (
        "content-security-policy",
        "default-src 'self'; img-src 'self' data:; style-src 'self'; script-src 'self'; \
         connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'",
    ),
];

/// How many query parameters Ktor reads; the rest are ignored.
const QUERY_LIMIT: usize = 1000;

/// Ktor's `URLDecodeException`, with its message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodeError(pub String);

/// Ktor's `decodeURLPart` (`plus_is_space` false) and
/// `decodeURLQueryComponent`: `%XX` runs become their UTF-8 text, malformed
/// bytes U+FFFD as Java's decoder replaces them. Works in UTF-16 units, as Kotlin does, so the positions in
/// its error messages match.
pub fn decode(text: &str, plus_is_space: bool) -> Result<String, DecodeError> {
    if !text.contains('%') && !(plus_is_space && text.contains('+')) {
        return Ok(text.to_string());
    }
    let units: Vec<u16> = text.encode_utf16().collect();
    let end = units.len();
    let mut out: Vec<u16> = Vec::with_capacity(end);
    let mut index = 0;
    while index < end {
        let unit = units[index];
        if plus_is_space && unit == u16::from(b'+') {
            out.push(u16::from(b' '));
            index += 1;
        } else if unit == u16::from(b'%') {
            let mut bytes = Vec::new();
            while index < end && units[index] == u16::from(b'%') {
                if index + 2 >= end {
                    let rest = String::from_utf16_lossy(&units[index..]);
                    return Err(DecodeError(format!(
                        "Incomplete trailing HEX escape: {rest}, in {text} at {index}"
                    )));
                }
                let (high, low) = (hex_digit(units[index + 1]), hex_digit(units[index + 2]));
                let (Some(high), Some(low)) = (high, low) else {
                    let shown = String::from_utf16_lossy(&units[index + 1..index + 3]);
                    return Err(DecodeError(format!(
                        "Wrong HEX escape: %{shown}, in {text}, at {index}"
                    )));
                };
                bytes.push(high * 16 + low);
                index += 3;
            }
            out.extend(kt::string_from_utf8(&bytes).encode_utf16());
        } else {
            out.push(unit);
            index += 1;
        }
    }
    Ok(String::from_utf16_lossy(&out))
}

fn hex_digit(unit: u16) -> Option<u8> {
    let digit = char::from_u32(u32::from(unit))?.to_digit(16)?;
    u8::try_from(digit).ok()
}

/// The path's segments as Ktor's routing sees them: decoded one by one,
/// empty ones dropped except a last one after a trailing slash. A path that
/// doesn't decode fails as a whole, before any route is looked at.
pub fn segments(path: &str) -> Result<Vec<String>, DecodeError> {
    if path.is_empty() || path == "/" {
        return Ok(Vec::new());
    }
    decode(path, false)?;
    let parts: Vec<&str> = path.split('/').collect();
    let last = parts.len() - 1;
    let mut segments = Vec::new();
    for (k, part) in parts.iter().enumerate() {
        if !part.is_empty() || (k == last && path.ends_with('/')) {
            segments.push(decode(part, false)?);
        }
    }
    Ok(segments)
}

/// Whether two parameter names are the same to Ktor, whose parameters
/// compare names without case.
fn same_name(a: &str, b: &str) -> bool {
    a == b || a.to_lowercase() == b.to_lowercase()
}

/// A request's query parameters, decoded as Ktor decodes them: every one at
/// once, so one bad escape anywhere fails the call. A name given without `=`
/// is there with no values, and reads as "".
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Query {
    groups: Vec<(String, Vec<String>)>,
}

impl Query {
    /// Ktor's `parseQueryString` and `encodeParameters`: `&` separates,
    /// the first `=` splits a name from its value, both are trimmed, a
    /// parameter with no name is dropped, and `+` is a space only in values.
    pub fn parse(query: &str) -> Result<Query, DecodeError> {
        let mut raw: Vec<(String, Vec<String>)> = Vec::new();
        for piece in query.split('&').take(QUERY_LIMIT) {
            match piece.split_once('=') {
                None => {
                    let name = muxview_core::kt::trim(piece);
                    if !name.is_empty() {
                        group(&mut raw, name);
                    }
                }
                Some((name, value)) => {
                    let name = muxview_core::kt::trim(name);
                    if !name.is_empty() {
                        let value = muxview_core::kt::trim(value).to_string();
                        group(&mut raw, name).push(value);
                    }
                }
            }
        }
        let mut groups: Vec<(String, Vec<String>)> = Vec::new();
        for (name, values) in raw {
            let values = values
                .iter()
                .map(|value| decode(value, true))
                .collect::<Result<Vec<_>, _>>()?;
            group(&mut groups, &decode(&name, false)?).extend(values);
        }
        Ok(Query { groups })
    }

    /// The first value given for `name`, "" for a name given without one.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.all(name)
            .map(|values| values.first().map(String::as_str).unwrap_or(""))
    }

    /// Every value given for `name`.
    pub fn all(&self, name: &str) -> Option<&[String]> {
        self.groups
            .iter()
            .find(|(known, _)| same_name(known, name))
            .map(|(_, values)| values.as_slice())
    }
}

fn group<'a>(groups: &'a mut Vec<(String, Vec<String>)>, name: &str) -> &'a mut Vec<String> {
    let at = match groups.iter().position(|(known, _)| same_name(known, name)) {
        Some(at) => at,
        None => {
            groups.push((name.to_string(), Vec::new()));
            groups.len() - 1
        }
    };
    &mut groups[at].1
}

/// Ktor's pattern for a `Cookie` header, with Java's `\s`.
static COOKIE_PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(^|;)[ \t\n\x0B\x0C\r]*([^;={} \t\n\x0B\x0C\r]+)[ \t\n\x0B\x0C\r]*(=[ \t\n\x0B\x0C\r]*("[^"]*"|[^;]*))?"#,
    )
    .expect("the cookie pattern compiles")
});

/// A header's value as Ktor's CIO engine reads it: its line decoded as
/// UTF-8 by kotlinx-io, each malformed sequence one U+FFFD.
pub fn header_text(value: &HeaderValue) -> String {
    utf8::kotlinx(value.as_bytes())
}

/// The first value of the header `name`, as Ktor reads it.
pub fn header(headers: &HeaderMap, name: &str) -> Option<String> {
    headers.get(name).map(header_text)
}

/// The cookie `name` as Ktor's `request.cookies[name]` gives it: from every
/// `Cookie` header, the last one named so, its quotes taken off, then
/// URI-decoded, which fails for a bad escape.
pub fn cookie(headers: &HeaderMap, name: &str) -> Result<Option<String>, DecodeError> {
    let mut found = None;
    for value in headers.get_all(http::header::COOKIE) {
        let text = header_text(value);
        for captures in COOKIE_PATTERN.captures_iter(&text) {
            let key = captures.get(2).map_or("", |m| m.as_str());
            if key.starts_with('$') || key != name {
                continue;
            }
            let value = captures.get(4).map_or("", |m| m.as_str());
            let value = if value.len() >= 2 && value.starts_with('"') && value.ends_with('"') {
                &value[1..value.len() - 1]
            } else {
                value
            };
            found = Some(value.to_string());
        }
    }
    found.map(|raw| decode(&raw, true)).transpose()
}

/// A request as the handlers see it.
pub struct Request {
    pub method: Method,
    /// The request target as sent, which Ktor's messages quote.
    pub uri: String,
    pub path: String,
    pub query: Option<String>,
    pub headers: HeaderMap,
    pub remote: SocketAddr,
    pub body: Option<Incoming>,
}

impl Request {
    /// The whole body as UTF-8 text, decoded as Java decodes it. Ktor
    /// would honour a charset the request names; the page always sends
    /// UTF-8.
    pub async fn text(&mut self) -> String {
        let Some(body) = self.body.take() else {
            return String::new();
        };
        match body.collect().await {
            Ok(collected) => kt::string_from_utf8(&collected.to_bytes()),
            Err(_) => String::new(),
        }
    }

    /// The client's address, as Ktor's `origin.remoteHost` keys sign-in
    /// failures by it.
    pub fn client(&self) -> String {
        self.remote.ip().to_string()
    }
}

/// What a response carries after the security headers.
pub enum Body {
    Empty,
    Full(Option<Bytes>),
    /// Written as it comes, chunked: an event stream or NDJSON.
    Stream(mpsc::Receiver<Bytes>),
    /// No answer at all: the connection closes, as Ktor's does when a
    /// failure cancelled the call before it could answer.
    Cut,
}

impl http_body::Body for Body {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        match self.get_mut() {
            Body::Empty | Body::Cut => Poll::Ready(None),
            Body::Full(data) => Poll::Ready(data.take().map(|data| Ok(Frame::data(data)))),
            Body::Stream(receiver) => receiver
                .poll_recv(cx)
                .map(|data| data.map(|data| Ok(Frame::data(data)))),
        }
    }

    fn is_end_stream(&self) -> bool {
        matches!(self, Body::Empty | Body::Full(None) | Body::Cut)
    }

    fn size_hint(&self) -> SizeHint {
        match self {
            Body::Empty | Body::Full(None) | Body::Cut => SizeHint::with_exact(0),
            Body::Full(Some(data)) => SizeHint::with_exact(data.len() as u64),
            Body::Stream(_) => SizeHint::default(),
        }
    }
}

/// An answer: its status, the headers after the security ones in the order
/// Ktor writes them, and its body.
pub struct Reply {
    pub status: StatusCode,
    pub headers: Vec<(HeaderName, HeaderValue)>,
    pub body: Body,
}

impl Reply {
    /// No body; hyper adds `Content-Length: 0` except for HEAD, as Ktor does.
    pub fn empty(status: StatusCode) -> Reply {
        Reply {
            status,
            headers: Vec::new(),
            body: Body::Empty,
        }
    }

    /// No answer: the connection closes without one.
    pub fn cut() -> Reply {
        Reply {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            headers: Vec::new(),
            body: Body::Cut,
        }
    }

    /// Ktor's `respondText`, or the text of an exception it answers with.
    pub fn text(status: StatusCode, text: &str, content_type: &'static str) -> Reply {
        Reply::empty(status).with_body(Bytes::from(text.to_string()), content_type)
    }

    /// A text body as Ktor answers an exception it maps to a status.
    pub fn plain(status: StatusCode, text: &str) -> Reply {
        Reply::text(status, text, "text/plain; charset=UTF-8")
    }

    /// A file of the page, as Ktor's static route answers with it, and how
    /// long a browser may keep it.
    pub fn file(
        bytes: std::borrow::Cow<'static, [u8]>,
        content_type: &'static str,
        cache_control: Option<&'static str>,
    ) -> Reply {
        let data = match bytes {
            std::borrow::Cow::Borrowed(bytes) => Bytes::from_static(bytes),
            std::borrow::Cow::Owned(bytes) => Bytes::from(bytes),
        };
        let mut reply = Reply::empty(StatusCode::OK);
        if let Some(cache_control) = cache_control {
            reply = reply.with_header(CACHE_CONTROL, HeaderValue::from_static(cache_control));
        }
        reply.with_body(data, content_type)
    }

    /// The Kotlin server's `call.json`: never cached.
    pub fn json<T: ToJson + ?Sized>(status: StatusCode, value: &T) -> Reply {
        Reply::json_text(status, Json::stringify(value))
    }

    /// `call.json` with the JSON already written.
    pub fn json_text(status: StatusCode, text: String) -> Reply {
        Reply::empty(status)
            .with_header(CACHE_CONTROL, HeaderValue::from_static("no-store"))
            .with_body(Bytes::from(text), "application/json")
    }

    /// The Kotlin server's `call.fail`: `{"error":…,"code":…}`.
    pub fn fail(status: StatusCode, message: &str, code: Option<&str>) -> Reply {
        Reply::json_text(status, Json::obj(&[("error", &message), ("code", &code)]))
    }

    pub fn with_header(mut self, name: HeaderName, value: HeaderValue) -> Reply {
        self.headers.push((name, value));
        self
    }

    /// A `Set-Cookie` header, which Ktor writes before the ones `json` adds.
    pub fn with_cookie(mut self, cookie: &str) -> Reply {
        let value = HeaderValue::from_str(cookie).expect("cookies are visible ASCII");
        self.headers.insert(0, (SET_COOKIE, value));
        self
    }

    fn with_body(mut self, data: Bytes, content_type: &'static str) -> Reply {
        self.headers
            .push((CONTENT_LENGTH, HeaderValue::from(data.len())));
        self.headers
            .push((CONTENT_TYPE, HeaderValue::from_static(content_type)));
        self.body = Body::Full(Some(data));
        self
    }

    /// A streamed body with this content type: no length, so it goes
    /// chunked. `headers` come first, then `Transfer-Encoding` and the type,
    /// in the order Ktor writes them.
    pub fn stream(
        status: StatusCode,
        headers: &[(&'static str, &'static str)],
        content_type: &'static str,
        body: mpsc::Receiver<Bytes>,
    ) -> Reply {
        let mut reply = Reply {
            status,
            headers: Vec::new(),
            body: Body::Stream(body),
        };
        for (name, value) in headers {
            reply = reply.with_header(
                HeaderName::from_static(name),
                HeaderValue::from_static(value),
            );
        }
        reply
            .with_header(TRANSFER_ENCODING, HeaderValue::from_static("chunked"))
            .with_header(CONTENT_TYPE, HeaderValue::from_static(content_type))
    }

    /// The response hyper writes. An empty answer to anything but HEAD says
    /// `Content-Length: 0` before any `Connection` header hyper adds, as
    /// Ktor writes it.
    fn into_response(self, head: bool) -> Response<Body> {
        let empty = matches!(self.body, Body::Empty) && !head;
        // hyper drops a length header from a body that has ended and writes
        // its own last, so the empty body is one that has yet to end.
        let body = if empty {
            Body::Full(Some(Bytes::new()))
        } else {
            self.body
        };
        let mut response = Response::new(body);
        *response.status_mut() = self.status;
        let headers = response.headers_mut();
        for (name, value) in SECURITY_HEADERS {
            headers.append(name, HeaderValue::from_static(value));
        }
        for (name, value) in self.headers {
            headers.append(name, value);
        }
        if empty {
            headers.append(CONTENT_LENGTH, HeaderValue::from_static("0"));
        }
        response
    }
}

/// Why a connection closed without an answer.
#[derive(Debug)]
struct Unanswered;

impl std::fmt::Display for Unanswered {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the call ended without an answer")
    }
}

impl std::error::Error for Unanswered {}

/// What answers each request.
pub type Handler =
    Arc<dyn Fn(Request) -> Pin<Box<dyn Future<Output = Reply> + Send>> + Send + Sync>;

/// Answers connections on `listener` until the process ends.
pub async fn serve(listener: TcpListener, handler: Handler) {
    loop {
        let (stream, remote) = match listener.accept().await {
            Ok(accepted) => accepted,
            Err(error) => {
                eprintln!("muxview-web: can't accept a connection: {error}");
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                continue;
            }
        };
        let handler = handler.clone();
        tokio::spawn(async move {
            let cut = Arc::new(AtomicBool::new(false));
            let socket = Socket {
                stream: Some(stream),
                cut: cut.clone(),
            };
            let service = service_fn(move |request: hyper::Request<Incoming>| {
                let (handler, cut) = (handler.clone(), cut.clone());
                async move {
                    let (parts, body) = request.into_parts();
                    let head = parts.method == Method::HEAD;
                    let target = parts
                        .uri
                        .path_and_query()
                        .map_or_else(|| parts.uri.to_string(), |p| p.as_str().to_string());
                    let request = Request {
                        method: parts.method,
                        path: parts.uri.path().to_string(),
                        query: parts.uri.query().map(str::to_string),
                        uri: target,
                        headers: parts.headers,
                        remote,
                        body: Some(body),
                    };
                    let reply = handler(request).await;
                    if matches!(reply.body, Body::Cut) {
                        // hyper writes nothing when the service fails, and
                        // drops the socket.
                        cut.store(true, Ordering::Release);
                        return Err(Unanswered);
                    }
                    Ok(reply.into_response(head))
                }
            });
            let _ = http1::Builder::new()
                .title_case_headers(true)
                .auto_date_header(false)
                .serve_connection(TokioIo::new(socket), service)
                .await;
        });
    }
}

/// How long a cut connection goes on taking what the client still sends:
/// Ktor CIO's idle limit.
const LINGER: Duration = Duration::from_secs(45);

/// A connection's socket, which ends as Ktor's does once a call was cut.
/// Ktor closes the answer side, so the client reads the end at once and no
/// reset, and then leaves the rest of the body unread for as long as the
/// client holds on. Dropping a socket with unread bytes would send a reset
/// instead; reading the rest and dropping it, for no longer than Ktor's idle
/// limit, lets a client still sending finish without holding the socket
/// forever.
struct Socket {
    /// Taken only when the socket is dropped.
    stream: Option<TcpStream>,
    cut: Arc<AtomicBool>,
}

impl Socket {
    fn stream(self: Pin<&mut Self>) -> std::io::Result<Pin<&mut TcpStream>> {
        match self.get_mut().stream.as_mut() {
            Some(stream) => Ok(Pin::new(stream)),
            None => Err(std::io::ErrorKind::NotConnected.into()),
        }
    }
}

impl AsyncRead for Socket {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        match self.stream() {
            Ok(stream) => stream.poll_read(cx, buf),
            Err(error) => Poll::Ready(Err(error)),
        }
    }
}

impl AsyncWrite for Socket {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        match self.stream() {
            Ok(stream) => stream.poll_write(cx, buf),
            Err(error) => Poll::Ready(Err(error)),
        }
    }

    fn poll_write_vectored(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[std::io::IoSlice<'_>],
    ) -> Poll<std::io::Result<usize>> {
        match self.stream() {
            Ok(stream) => stream.poll_write_vectored(cx, bufs),
            Err(error) => Poll::Ready(Err(error)),
        }
    }

    fn is_write_vectored(&self) -> bool {
        self.stream
            .as_ref()
            .is_some_and(AsyncWrite::is_write_vectored)
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.stream() {
            Ok(stream) => stream.poll_flush(cx),
            Err(error) => Poll::Ready(Err(error)),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.stream() {
            Ok(stream) => stream.poll_shutdown(cx),
            Err(error) => Poll::Ready(Err(error)),
        }
    }
}

impl Drop for Socket {
    fn drop(&mut self) {
        if !self.cut.load(Ordering::Acquire) {
            return;
        }
        if let (Some(stream), Ok(runtime)) =
            (self.stream.take(), tokio::runtime::Handle::try_current())
        {
            runtime.spawn(linger(stream));
        }
    }
}

/// Ends a cut connection: the answer side closes, and what the client still
/// sends is read and dropped until it stops or [LINGER] runs out.
async fn linger(mut stream: TcpStream) {
    if stream.shutdown().await.is_err() {
        return;
    }
    let mut sink = vec![0; 64 * 1024];
    let _ = tokio::time::timeout(LINGER, async {
        while matches!(stream.read(&mut sink).await, Ok(read) if read > 0) {}
    })
    .await;
}
