//! The page's API, answered as the Kotlin server's `Api.kt` answers it.

use std::sync::Arc;
use std::time::Duration;

use http::{Method, StatusCode};
use muxview_core::json::Json;

use crate::auth::Auth;
use crate::hosts::{Host, Hosts};
use crate::http::{self as web, Query, Reply, Request};
use crate::{obj, statics, views};

/// Everything the server shares between calls.
pub struct WebState {
    pub hosts: Hosts,
    pub auth: Auth,
}

impl WebState {
    pub fn new(hosts: Hosts, auth: Auth) -> WebState {
        WebState { hosts, auth }
    }
}

/// Each answer the API gives, as its route names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Endpoint {
    Login,
    Logout,
    Me,
    Hosts,
}

/// The routes, as Ktor's routing table holds them. No two routes take the
/// same method on paths that can match the same request.
static ROUTES: [(Method, &str, Endpoint); 4] = [
    (Method::POST, "/api/login", Endpoint::Login),
    (Method::POST, "/api/logout", Endpoint::Logout),
    (Method::GET, "/api/me", Endpoint::Me),
    (Method::GET, "/api/hosts", Endpoint::Hosts),
];

/// The path parameters a route matched, by name.
type Params = Vec<(&'static str, String)>;

/// `pattern`'s parameters when `segments` match it: constant parts as they
/// are, `{name}` any segment but an empty one.
fn matches(pattern: &'static str, segments: &[String]) -> Option<Params> {
    let parts: Vec<&'static str> = pattern.split('/').filter(|p| !p.is_empty()).collect();
    if parts.len() != segments.len() {
        return None;
    }
    let mut params = Vec::new();
    for (part, segment) in parts.iter().zip(segments) {
        match part.strip_prefix('{').and_then(|p| p.strip_suffix('}')) {
            Some(name) if !segment.is_empty() => params.push((name, segment.clone())),
            Some(_) => return None,
            None if part == segment => {}
            None => return None,
        }
    }
    Some(params)
}

/// Where Ktor's routing sends a request.
enum Resolved {
    Route(Endpoint, Params),
    /// The page's files, for any GET no route takes.
    Static,
    /// `/` when the page was not built into the server.
    NotBuilt,
    /// A route whose path is all constant parts matched, but not its method.
    MethodNotAllowed,
    NotFound,
}

/// Ktor answers 405 only when a route of constant parts matched the whole
/// path; a path with parameters, or the page's catch-all, gives 404.
fn resolve(method: &Method, segments: &[String], built: bool) -> Resolved {
    let mut constant_path = false;
    for (route_method, pattern, endpoint) in &ROUTES {
        if let Some(params) = matches(pattern, segments) {
            if route_method == method {
                return Resolved::Route(*endpoint, params);
            }
            constant_path |= params.is_empty();
        }
    }
    if built {
        if method == Method::GET {
            return Resolved::Static;
        }
    } else if segments.is_empty() {
        if method == Method::GET {
            return Resolved::NotBuilt;
        }
        constant_path = true;
    }
    if constant_path {
        Resolved::MethodNotAllowed
    } else {
        Resolved::NotFound
    }
}

/// A request a route took: its path parameters and decoded query.
pub struct Call {
    pub request: Request,
    params: Params,
    segments: Vec<String>,
    pub query: Query,
}

impl Call {
    /// Ktor's `call.parameters[name]`: a query parameter of that name comes
    /// before the path's.
    pub fn param(&self, name: &str) -> String {
        if let Some(value) = self.query.get(name) {
            return value.to_string();
        }
        self.params
            .iter()
            .find(|(known, _)| *known == name)
            .map(|(_, value)| value.clone())
            .unwrap_or_default()
    }

    fn header(&self, name: &str) -> Option<String> {
        web::header(&self.request.headers, name)
    }

    /// The sign-in cookie; Err is the answer Ktor gives for one that does
    /// not decode, the exception's message as a 500.
    fn session_cookie(&self) -> Result<Option<String>, Reply> {
        web::cookie(&self.request.headers, Auth::COOKIE)
            .map_err(|error| Reply::plain(StatusCode::INTERNAL_SERVER_ERROR, &error.0))
    }
}

/// The server's handler for every request.
pub fn handler(state: Arc<WebState>) -> web::Handler {
    Arc::new(move |request| {
        let state = state.clone();
        Box::pin(async move { handle(&state, request).await })
    })
}

async fn handle(state: &WebState, request: Request) -> Reply {
    let segments = match web::segments(&request.path) {
        Ok(segments) => segments,
        Err(_) => {
            let message = format!("Url decode failed for {}", request.uri);
            return Reply::plain(StatusCode::BAD_REQUEST, &message);
        }
    };
    let resolved = resolve(&request.method, &segments, statics::built());
    let (endpoint, params) = match resolved {
        Resolved::Route(endpoint, params) => (Some(endpoint), params),
        Resolved::Static | Resolved::NotBuilt => (None, Vec::new()),
        Resolved::MethodNotAllowed => return Reply::empty(StatusCode::METHOD_NOT_ALLOWED),
        Resolved::NotFound => return Reply::empty(StatusCode::NOT_FOUND),
    };
    // Ktor decodes every query parameter once a route takes the call.
    let query = match Query::parse(request.query.as_deref().unwrap_or("")) {
        Ok(query) => query,
        Err(_) => {
            let message = format!("Url decode failed for query parameters of {}", request.uri);
            return Reply::plain(StatusCode::BAD_REQUEST, &message);
        }
    };
    let call = Call {
        request,
        params,
        segments,
        query,
    };
    match endpoint {
        Some(Endpoint::Login) => login(state, call).await,
        Some(Endpoint::Logout) => logout(state, call),
        Some(Endpoint::Me) => me(state, &call),
        Some(Endpoint::Hosts) => hosts(state, &call),
        None if statics::built() => page(&call),
        None => Reply::text(
            StatusCode::OK,
            statics::NOT_BUILT,
            "text/plain; charset=UTF-8",
        ),
    }
}

/// The page's file for the path; Ktor's static route reads the path from
/// its parameter, which a query parameter of that name shadows.
fn page(call: &Call) -> Reply {
    let relative = match call.query.all("static-content-path-parameter") {
        Some(values) => values.join("/"),
        None => call.segments.join("/"),
    };
    match statics::resolve(&relative) {
        Ok(Some(file)) => Reply::file(file.bytes, file.content_type),
        Ok(None) => Reply::empty(StatusCode::NOT_FOUND),
        Err(message) => Reply::plain(StatusCode::BAD_REQUEST, &message),
    }
}

async fn login(state: &WebState, mut call: Call) -> Reply {
    if call.header(Auth::HEADER).as_deref() != Some("1") {
        return missing_header();
    }
    let client = call.request.client();
    // The page words these by their codes, in its language.
    if state.auth.locked_out(&client) {
        return Reply::fail(
            StatusCode::TOO_MANY_REQUESTS,
            "Too many wrong tokens. Wait ten minutes.",
            Some("locked_out"),
        );
    }
    let text = call.request.text().await;
    let token = Json::parse(&text)
        .ok()
        .and_then(|body| body.get("token").map(|token| token.str()))
        .unwrap_or_default();
    if !state.auth.matches(&token) {
        state.auth.failed(&client);
        tokio::time::sleep(Duration::from_secs(1)).await;
        return Reply::fail(
            StatusCode::UNAUTHORIZED,
            "That token is not right",
            Some("wrong_token"),
        );
    }
    state.auth.succeeded(&client);
    let cookie = format!(
        "{}={}; Max-Age={}; Path=/; {}HttpOnly; SameSite=Strict; $x-enc=URI_ENCODING",
        Auth::COOKIE,
        state.auth.sign_in(),
        Auth::SESSION_MILLIS / 1000,
        if over_https(&call) { "Secure; " } else { "" },
    );
    Reply::json(StatusCode::OK, &obj! { "signedIn" => true }).with_cookie(&cookie)
}

fn logout(state: &WebState, call: Call) -> Reply {
    if let Some(answer) = denied(state, &call, true) {
        return answer;
    }
    let cookie = match call.session_cookie() {
        Ok(cookie) => cookie,
        Err(answer) => return answer,
    };
    state.auth.sign_out(cookie.as_deref());
    let cookie = format!(
        "{}=; Max-Age=0; Path=/; HttpOnly; $x-enc=URI_ENCODING",
        Auth::COOKIE
    );
    Reply::json(StatusCode::OK, &obj! { "signedIn" => false }).with_cookie(&cookie)
}

fn me(state: &WebState, call: &Call) -> Reply {
    match call.session_cookie() {
        Ok(cookie) => Reply::json(
            StatusCode::OK,
            &obj! { "signedIn" => state.auth.knows(cookie.as_deref()) },
        ),
        Err(answer) => answer,
    }
}

fn hosts(state: &WebState, call: &Call) -> Reply {
    if let Some(answer) = denied(state, call, false) {
        return answer;
    }
    let hosts: Vec<_> = state
        .hosts
        .all()
        .map(|host| views::host(&host.config))
        .collect();
    Reply::json(StatusCode::OK, &obj! { "hosts" => hosts })
}

fn missing_header() -> Reply {
    let message = format!("Missing the {} header", Auth::HEADER);
    Reply::fail(StatusCode::FORBIDDEN, &message, None)
}

/// None when the call may go on; otherwise the answer that turns it away.
fn denied(state: &WebState, call: &Call, mutating: bool) -> Option<Reply> {
    let bearer = call
        .header("authorization")
        .filter(|header| header.starts_with("Bearer "));
    // A token tried as a bearer counts like one tried at sign-in, so scripts
    // can't guess it faster than the page can.
    if let Some(bearer) = &bearer {
        let client = call.request.client();
        if state.auth.locked_out(&client) {
            return Some(Reply::fail(
                StatusCode::TOO_MANY_REQUESTS,
                "Too many wrong tokens. Wait ten minutes.",
                None,
            ));
        }
        if !state.auth.bearer(Some(bearer)) {
            state.auth.failed(&client);
            return Some(Reply::fail(
                StatusCode::UNAUTHORIZED,
                "That token is not right",
                Some("signed_out"),
            ));
        }
    }
    let signed_in = bearer.is_some()
        || match call.session_cookie() {
            Ok(cookie) => state.auth.knows(cookie.as_deref()),
            Err(answer) => return Some(answer),
        };
    if !signed_in {
        return Some(Reply::fail(
            StatusCode::UNAUTHORIZED,
            "Sign in first",
            Some("signed_out"),
        ));
    }
    if mutating && call.header(Auth::HEADER).as_deref() != Some("1") {
        return Some(missing_header());
    }
    None
}

/// The host the path names, or the answer for a name no host has.
#[allow(dead_code)]
fn host<'a>(state: &'a WebState, call: &Call) -> Result<&'a Arc<Host>, Reply> {
    state
        .hosts
        .get(&call.param("host"))
        .ok_or_else(|| Reply::fail(StatusCode::NOT_FOUND, "No host by that name", None))
}

/// Whether the page came over HTTPS, as a proxy in front says.
fn over_https(call: &Call) -> bool {
    let first = |header: Option<String>| {
        header.map(|value| value.split(',').next().unwrap_or("").to_string())
    };
    if let Some(proto) = first(call.header("x-forwarded-proto"))
        && muxview_core::kt::trim(&proto).eq_ignore_ascii_case("https")
    {
        return true;
    }
    first(call.header("forwarded")).is_some_and(|element| {
        element
            .split(';')
            .any(|part| muxview_core::kt::trim(part).eq_ignore_ascii_case("proto=https"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn segs(path: &str) -> Vec<String> {
        web::segments(path).unwrap()
    }

    fn kind(method: Method, path: &str) -> &'static str {
        match resolve(&method, &segs(path), true) {
            Resolved::Route(..) => "route",
            Resolved::Static => "static",
            Resolved::NotBuilt => "not built",
            Resolved::MethodNotAllowed => "405",
            Resolved::NotFound => "404",
        }
    }

    #[test]
    fn routes_resolve_as_ktor_resolves_them() {
        assert_eq!(kind(Method::GET, "/api/me"), "route");
        assert_eq!(kind(Method::GET, "/api//me"), "route");
        assert_eq!(kind(Method::GET, "/api/me/"), "static");
        assert_eq!(kind(Method::GET, "/api/login"), "static");
        assert_eq!(kind(Method::POST, "/api/me"), "405");
        assert_eq!(kind(Method::HEAD, "/api/hosts"), "405");
        assert_eq!(kind(Method::OPTIONS, "/api/login"), "405");
        assert_eq!(kind(Method::POST, "/"), "404");
        assert_eq!(kind(Method::HEAD, "/"), "404");
        assert_eq!(kind(Method::PUT, "/api/nothing"), "404");
    }

    #[test]
    fn without_the_page_only_the_root_answers() {
        assert!(matches!(
            resolve(&Method::GET, &[], false),
            Resolved::NotBuilt
        ));
        assert!(matches!(
            resolve(&Method::POST, &[], false),
            Resolved::MethodNotAllowed
        ));
        assert!(matches!(
            resolve(&Method::GET, &segs("/app.js"), false),
            Resolved::NotFound
        ));
    }

    #[test]
    fn a_parameter_takes_any_segment_but_an_empty_one() {
        assert_eq!(
            matches("/api/hosts/{host}/agents", &segs("/api/hosts/a%20b/agents")),
            Some(vec![("host", "a b".to_string())])
        );
        assert_eq!(matches("/api/hosts/{host}", &segs("/api/hosts/")), None);
    }
}
