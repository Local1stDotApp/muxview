//! The page's API, answered as the Kotlin server's `Api.kt` answers it.

use std::sync::Arc;
use std::time::Duration;

use http::{Method, StatusCode};
use indexmap::{IndexMap, IndexSet};
use muxview_core::json::{Json, JsonVal};
use muxview_core::{
    AgentError, AgentHome, AgentKind, AgentLiveState, AgentSessionScan, AgentStartOptions,
};

use crate::auth::Auth;
use crate::completions::Completions;
use crate::hosts::{Host, Hosts, ListLive};
use crate::http::{self as web, Query, Reply, Request};
use crate::{obj, statics, views};

/// Everything the server shares between calls.
pub struct WebState {
    pub hosts: Hosts,
    pub auth: Auth,
    pub completions: Completions,
}

impl WebState {
    pub fn new(hosts: Hosts, auth: Auth) -> WebState {
        WebState {
            hosts,
            auth,
            completions: Completions::default(),
        }
    }
}

/// The longest word the page completes or searches for.
const MAX_QUERY: usize = 200;

/// Each answer the API gives, as its route names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Endpoint {
    Login,
    Logout,
    Me,
    Hosts,
    Agents,
    Sessions,
    Live,
    New,
    Start,
    Details,
    Projects,
    Project,
    Complete,
    Suggestion,
}

/// The routes, as Ktor's routing table holds them. No two routes take the
/// same method on paths that can match the same request.
static ROUTES: &[(Method, &str, Endpoint)] = &[
    (Method::POST, "/api/login", Endpoint::Login),
    (Method::POST, "/api/logout", Endpoint::Logout),
    (Method::GET, "/api/me", Endpoint::Me),
    (Method::GET, "/api/hosts", Endpoint::Hosts),
    (Method::GET, "/api/hosts/{host}/agents", Endpoint::Agents),
    (
        Method::GET,
        "/api/hosts/{host}/agents/{kind}/sessions",
        Endpoint::Sessions,
    ),
    (
        Method::GET,
        "/api/hosts/{host}/agents/{kind}/live",
        Endpoint::Live,
    ),
    (
        Method::GET,
        "/api/hosts/{host}/agents/{kind}/new",
        Endpoint::New,
    ),
    (
        Method::POST,
        "/api/hosts/{host}/agents/{kind}/start",
        Endpoint::Start,
    ),
    (
        Method::POST,
        "/api/hosts/{host}/agents/{kind}/sessions/details",
        Endpoint::Details,
    ),
    (
        Method::GET,
        "/api/hosts/{host}/agents/{kind}/projects",
        Endpoint::Projects,
    ),
    (
        Method::GET,
        "/api/hosts/{host}/agents/{kind}/project",
        Endpoint::Project,
    ),
    (
        Method::GET,
        "/api/hosts/{host}/agents/{kind}/sessions/{id}/complete",
        Endpoint::Complete,
    ),
    (
        Method::GET,
        "/api/hosts/{host}/agents/{kind}/sessions/{id}/suggestion",
        Endpoint::Suggestion,
    ),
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
    for (route_method, pattern, endpoint) in ROUTES {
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

async fn handle(state: &Arc<WebState>, request: Request) -> Reply {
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
        Some(Endpoint::Agents) => agents(state, &call).await,
        Some(Endpoint::Sessions) => sessions(state, &call).await,
        Some(Endpoint::Live) => live(state, &call).await,
        Some(Endpoint::New) => new_form(state, &call).await,
        Some(Endpoint::Start) => start(state, call).await,
        Some(Endpoint::Details) => details(state, call).await,
        Some(Endpoint::Projects) => projects(state, &call).await,
        Some(Endpoint::Project) => project(state, &call).await,
        Some(Endpoint::Complete) => complete(state, &call).await,
        Some(Endpoint::Suggestion) => suggestion(state, &call).await,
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
fn host(state: &WebState, call: &Call) -> Result<Arc<Host>, Reply> {
    state
        .hosts
        .get(&call.param("host"))
        .cloned()
        .ok_or_else(|| Reply::fail(StatusCode::NOT_FOUND, "No host by that name", None))
}

/// The host and the agent's folder the path names, or the answer that
/// says why there is none.
async fn target(state: &WebState, call: &Call) -> Result<(Arc<Host>, AgentHome), Reply> {
    let host = host(state, call)?;
    let Some(kind) = views::kind(&call.param("kind")) else {
        return Err(Reply::fail(
            StatusCode::NOT_FOUND,
            "No agent by that name",
            None,
        ));
    };
    let found = {
        let host = host.clone();
        io(move || Ok(host.home(kind)?)).await
    };
    match found {
        Ok(Some(home)) => Ok((host, home)),
        Ok(None) => {
            let message = format!(
                "{} has no folder on {}",
                kind.display_name(),
                host.config.name
            );
            Err(Reply::fail(StatusCode::NOT_FOUND, &message, None))
        }
        Err(error) => Err(Reply::fail(StatusCode::BAD_GATEWAY, &error.message(), None)),
    }
}

/// The request's body as JSON; None when it is not JSON.
async fn body(call: &mut Call) -> Option<JsonVal> {
    Json::parse(&call.request.text().await).ok()
}

/// Why a call failed, as `handled` words it.
#[derive(Debug)]
pub enum WebError {
    Agent(AgentError),
    NotRunning,
    NoDialog,
    CannotStart(AgentKind),
    UnknownFolder,
    NoFolder,
    Refused {
        status: StatusCode,
        code: String,
        message: String,
    },
}

impl From<AgentError> for WebError {
    fn from(error: AgentError) -> WebError {
        WebError::Agent(error)
    }
}

impl WebError {
    pub fn message(&self) -> String {
        match self {
            WebError::Agent(error) => error.message().to_string(),
            WebError::NotRunning => {
                "The agent is not running this session in Herdr. Continue it first.".to_string()
            }
            WebError::NoDialog => "The agent shows no dialog with that key.".to_string(),
            WebError::CannotStart(kind) => format!(
                "{0} cannot start here: Herdr must be installed on the host and the {0} command \
                 must be on the SSH login's PATH.",
                kind.display_name()
            ),
            WebError::UnknownFolder => {
                "That folder is not one the agent has worked in.".to_string()
            }
            WebError::NoFolder => {
                "The session's folder is not known, so there are no files to offer.".to_string()
            }
            WebError::Refused { message, .. } => message.clone(),
        }
    }
}

pub type WebResult<T> = Result<T, WebError>;

/// The answer for a call that failed, as the Kotlin server's `handled`
/// gives it.
pub fn failed(call: &Call, error: WebError) -> Reply {
    let message = error.message();
    match &error {
        WebError::NotRunning => Reply::fail(StatusCode::CONFLICT, &message, Some("not_running")),
        WebError::NoDialog => Reply::fail(StatusCode::CONFLICT, &message, Some("no_dialog")),
        WebError::CannotStart(_) => {
            Reply::fail(StatusCode::CONFLICT, &message, Some("cannot_start"))
        }
        WebError::UnknownFolder => {
            Reply::fail(StatusCode::BAD_REQUEST, &message, Some("unknown_folder"))
        }
        WebError::Agent(AgentError::Herdr(herdr)) => {
            Reply::fail(StatusCode::CONFLICT, &herdr.message, Some(&herdr.code))
        }
        WebError::Refused { status, code, .. } => Reply::fail(*status, &message, Some(code)),
        WebError::Agent(_) | WebError::NoFolder => {
            eprintln!(
                "muxview-web: a call to {} failed: {message}",
                call.request.uri
            );
            Reply::fail(StatusCode::BAD_GATEWAY, &message, None)
        }
    }
}

/// The Kotlin server's `handled { … }`.
fn handled(call: &Call, result: WebResult<Reply>) -> Reply {
    result.unwrap_or_else(|error| failed(call, error))
}

/// Runs blocking work (SSH, the agent core) off the server's threads. A
/// panic, such as a core function that is not ported yet, comes back as an
/// error instead of taking the server down.
pub async fn io<T: Send + 'static>(
    work: impl FnOnce() -> WebResult<T> + Send + 'static,
) -> WebResult<T> {
    match tokio::task::spawn_blocking(work).await {
        Ok(result) => result,
        Err(error) => {
            let message = match error.try_into_panic() {
                Ok(panic) => panic
                    .downcast_ref::<&str>()
                    .map(|text| text.to_string())
                    .or_else(|| panic.downcast_ref::<String>().cloned())
                    .unwrap_or_else(|| "The call ended early".to_string()),
                Err(_) => "The call was cancelled".to_string(),
            };
            Err(WebError::Agent(AgentError::other(message)))
        }
    }
}

/// Herdr's state on the host, as a session list words it.
fn herdr_word(host: &Host, state: Option<&AgentLiveState>) -> &'static str {
    match state {
        None if host.config.herdr => "unreachable",
        None => "off",
        Some(AgentLiveState::NotInstalled) => "missing",
        Some(AgentLiveState::NotRunning) => "stopped",
        Some(AgentLiveState::Running { .. }) => "running",
    }
}

/// What a session list shows besides its rows: whether Herdr runs there,
/// and the running agents whose log is not listed.
fn list_state(host: &Host, state: Option<&AgentLiveState>, live: Option<&ListLive>) -> JsonVal {
    let others: Vec<JsonVal> = live
        .map(|live| {
            live.others
                .iter()
                .map(|(id, agent)| views::other_agent(id, agent, live.resting.get(&agent.id())))
                .collect()
        })
        .unwrap_or_default();
    obj! {
        "herdr" => herdr_word(host, state),
        "others" => others,
    }
}

/// Adds `more`'s fields after `base`'s.
fn plus(base: JsonVal, more: JsonVal) -> JsonVal {
    match (base, more) {
        (JsonVal::Obj(mut base), JsonVal::Obj(more)) => {
            base.extend(more);
            JsonVal::Obj(base)
        }
        (base, _) => base,
    }
}

/// Herdr's live state, when the host keeps sessions running there; None
/// when Herdr is off or did not answer.
fn live_state(host: &Host) -> Option<AgentLiveState> {
    if host.config.herdr {
        host.remote.live_state().ok()
    } else {
        None
    }
}

/// Tabs opened from here close once their agent has sat idle past its
/// prompt cache, a few minutes apart at most, as XFiles' apps close theirs
/// while their list shows.
fn close_idle_tabs(host: &Arc<Host>, home: &AgentHome) {
    if host.config.herdr {
        let (host, home) = (host.clone(), home.clone());
        tokio::task::spawn_blocking(move || {
            let _ = host.close_idle_tabs(&home, &IndexSet::new(), false);
        });
    }
}

/// The permissions, model and effort the page picked for a new process, as
/// the agent takes them; one it does not know is left out. Codex's and Grok
/// Build's are checked against the list each keeps. Blocking.
fn start_options(host: &Host, home: &AgentHome, body: Option<&JsonVal>) -> AgentStartOptions {
    let pick = |key: &str| {
        body.and_then(|body| body.get(key))
            .map(|value| value.str())
            .filter(|value| !value.is_empty())
    };
    let options = AgentStartOptions {
        mode: pick("mode"),
        effort: pick("effort"),
        model: pick("model"),
    };
    if options.mode.is_none() && options.effort.is_none() && options.model.is_none() {
        return options;
    }
    let codex = if home.kind == AgentKind::Codex || home.kind == AgentKind::Grok {
        host.remote.codex_models(home).ok().flatten()
    } else {
        None
    };
    options.known(home.kind, codex.as_ref())
}

async fn agents(state: &WebState, call: &Call) -> Reply {
    if let Some(answer) = denied(state, call, false) {
        return answer;
    }
    let host = match host(state, call) {
        Ok(host) => host,
        Err(answer) => return answer,
    };
    let looked = {
        let host = host.clone();
        io(move || {
            let homes = host.homes(true)?;
            let live = if host.config.herdr {
                host.remote.live_state().ok()
            } else {
                None
            };
            Ok((homes, live))
        })
        .await
    };
    handled(
        call,
        looked.map(|(homes, live)| {
            let agents: Vec<JsonVal> = match &live {
                Some(AgentLiveState::Running { agents }) => {
                    agents.iter().map(views::agent).collect()
                }
                _ => Vec::new(),
            };
            Reply::json(
                StatusCode::OK,
                &obj! {
                    "host" => views::host(&host.config),
                    "homes" => homes.iter().map(views::home).collect::<Vec<_>>(),
                    "herdr" => herdr_word(&host, live.as_ref()),
                    "agents" => agents,
                },
            )
        }),
    )
}

async fn sessions(state: &WebState, call: &Call) -> Reply {
    if let Some(answer) = denied(state, call, false) {
        return answer;
    }
    let (host, home) = match target(state, call).await {
        Ok(target) => target,
        Err(answer) => return answer,
    };
    let looked = {
        let (host, home) = (host.clone(), home.clone());
        io(move || {
            let sessions = host.sessions(&home)?;
            let state = live_state(&host);
            let live = match &state {
                Some(AgentLiveState::Running { agents }) => {
                    Some(host.list_live(home.kind, &sessions, agents))
                }
                _ => None,
            };
            Ok((sessions, state, live))
        })
        .await
    };
    let reply = looked.map(|(sessions, live_state, live)| {
        let names = views::project_names(&sessions);
        let rows: Vec<JsonVal> = sessions
            .iter()
            .map(|session| {
                let agent = live
                    .as_ref()
                    .and_then(|live| live.by_session.get(&session.id.to_lowercase()));
                let resting = agent.and_then(|agent| live.as_ref()?.resting.get(&agent.id()));
                views::session(session, agent, &names, resting)
            })
            .collect();
        let page = obj! {
            "home" => views::home(&home),
            "host" => &host.config.name,
            "canStart" => host.can_start(&home, live_state.as_ref()),
            "sessions" => rows,
        };
        Reply::json(
            StatusCode::OK,
            &plus(page, list_state(&host, live_state.as_ref(), live.as_ref())),
        )
    });
    if reply.is_ok() {
        close_idle_tabs(&host, &home);
    }
    handled(call, reply)
}

// Who is working or waiting, looked at again every few seconds while a
// session list shows, as in the apps.
async fn live(state: &WebState, call: &Call) -> Reply {
    if let Some(answer) = denied(state, call, false) {
        return answer;
    }
    let (host, home) = match target(state, call).await {
        Ok(target) => target,
        Err(answer) => return answer,
    };
    let looked = {
        let (host, home) = (host.clone(), home.clone());
        io(move || {
            let state = live_state(&host);
            let live = match &state {
                Some(AgentLiveState::Running { agents }) => {
                    Some(host.list_live(home.kind, &host.known(&home)?, agents))
                }
                _ => None,
            };
            Ok((state, live))
        })
        .await
    };
    let reply = looked.map(|(live_state, live)| {
        let mut rows = muxview_core::json::JsonValObj::new();
        if let Some(live) = &live {
            for (id, agent) in &live.by_session {
                rows.insert(
                    id.clone(),
                    views::live_row(Some(agent), live.resting.get(&agent.id())),
                );
            }
        }
        let page = obj! { "sessions" => rows };
        Reply::json(
            StatusCode::OK,
            &plus(page, list_state(&host, live_state.as_ref(), live.as_ref())),
        )
    });
    if reply.is_ok() {
        close_idle_tabs(&host, &home);
    }
    handled(call, reply)
}

async fn new_form(state: &WebState, call: &Call) -> Reply {
    if let Some(answer) = denied(state, call, false) {
        return answer;
    }
    let (host, home) = match target(state, call).await {
        Ok(target) => target,
        Err(answer) => return answer,
    };
    let keep = call.query.get("project").map(str::to_string);
    let form = io(move || {
        let live = live_state(&host);
        // Codex's and Grok Build's models come from the list each keeps,
        // read again in case it changed.
        let codex = if home.kind == AgentKind::Codex || home.kind == AgentKind::Grok {
            host.remote.codex_models(&home).ok().flatten()
        } else {
            None
        };
        Ok(obj! {
            "home" => views::home(&home),
            "host" => &host.config.name,
            "speaker" => home.kind.speaker_name(),
            "canStart" => host.can_start(&home, live.as_ref()),
            "homeFolder" => views::home_folder(&home),
            "projects" => views::projects(&host.sessions(&home)?, keep.as_deref()),
            "herdrSession" => host.remote.herdr().map(|herdr| herdr.session),
            "choices" => views::start_choices(home.kind, codex.as_ref()),
        })
    })
    .await;
    handled(call, form.map(|form| Reply::json(StatusCode::OK, &form)))
}

async fn start(state: &WebState, mut call: Call) -> Reply {
    if let Some(answer) = denied(state, &call, true) {
        return answer;
    }
    let (host, home) = match target(state, &call).await {
        Ok(target) => target,
        Err(answer) => return answer,
    };
    let body = body(&mut call).await;
    let started = {
        let (host, home) = (host.clone(), home.clone());
        io(move || {
            let live = host.remote.live_state().ok();
            if !host.can_start(&home, live.as_ref()) {
                return Err(WebError::CannotStart(home.kind));
            }
            let home_folder = views::home_folder(&home);
            let asked = body
                .as_ref()
                .and_then(|body| body.get("cwd"))
                .map(|cwd| cwd.str())
                .filter(|cwd| !cwd.is_empty());
            // A folder the agent has worked in, or the home folder: no path
            // typed on the page.
            let project = match &asked {
                Some(cwd) => AgentSessionScan::projects(&host.sessions(&home)?)
                    .into_iter()
                    .find(|project| project.cwd.as_deref() == Some(cwd.as_str())),
                None => None,
            };
            if let Some(cwd) = &asked
                && *cwd != home_folder
                && project.is_none()
            {
                return Err(WebError::UnknownFolder);
            }
            let cwd = asked.unwrap_or(home_folder);
            let name = project.map_or_else(|| home.kind.display_name().to_string(), |p| p.name);
            let label = muxview_core::kt::take(&name, 24);
            let options = start_options(&host, &home, body.as_ref());
            Ok(host
                .remote
                .start(home.kind, &cwd, label, None, None, &options)?)
        })
        .await
    };
    let started = match started {
        Ok(started) => started,
        Err(error) => return failed(&call, error),
    };
    if let Some(session) = &started.session_id {
        host.opened(home.kind, session, &started);
    }
    host.note_started(&started.id());
    let reply = Reply::json(
        StatusCode::OK,
        &obj! {
            "agent" => views::agent(&started),
            "session" => started.session_id.as_ref().map(|id| id.to_lowercase()),
        },
    );
    // As after a start in XFiles' apps, idle tabs it opened close now.
    tokio::task::spawn_blocking(move || {
        let keep: IndexSet<String> = [started.id()].into_iter().collect();
        let _ = host.close_idle_tabs(&home, &keep, true);
    });
    reply
}

async fn details(state: &WebState, mut call: Call) -> Reply {
    if let Some(answer) = denied(state, &call, true) {
        return answer;
    }
    let (host, home) = match target(state, &call).await {
        Ok(target) => target,
        Err(answer) => return answer,
    };
    let ids: IndexSet<String> = body(&mut call)
        .await
        .and_then(|body| body.get("ids").and_then(JsonVal::as_arr).cloned())
        .unwrap_or_default()
        .iter()
        .map(JsonVal::str)
        .collect();
    let found = io(move || {
        let found = host.details(&home, &ids)?;
        let live: IndexMap<String, _> = host.live_agents(home.kind);
        let names = views::project_names(&host.known(&home)?);
        let rows: Vec<JsonVal> = found
            .iter()
            .map(|session| {
                views::session(session, live.get(&session.id.to_lowercase()), &names, None)
            })
            .collect();
        Ok(rows)
    })
    .await;
    handled(
        &call,
        found.map(|rows| Reply::json(StatusCode::OK, &obj! { "sessions" => rows })),
    )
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

/// An agent's projects, as the apps' Projects tab lists them: the folders
/// its sessions ran in, the newest first.
async fn projects(state: &WebState, call: &Call) -> Reply {
    if let Some(answer) = denied(state, call, false) {
        return answer;
    }
    let (host, home) = match target(state, call).await {
        Ok(target) => target,
        Err(answer) => return answer,
    };
    let page = io(move || {
        let live = live_state(&host);
        let projects = host.projects(&home)?;
        Ok(obj! {
            "home" => views::home(&home),
            "canStart" => host.can_start(&home, live.as_ref()),
            "homeFolder" => views::home_folder(&home),
            "projects" => projects.iter().map(views::project).collect::<Vec<_>>(),
        })
    })
    .await;
    handled(call, page.map(|page| Reply::json(StatusCode::OK, &page)))
}

// The key is a folder's name or path, so it comes as a query, slashes and
// all.
async fn project(state: &WebState, call: &Call) -> Reply {
    if let Some(answer) = denied(state, call, false) {
        return answer;
    }
    let (host, home) = match target(state, call).await {
        Ok(target) => target,
        Err(answer) => return answer,
    };
    let key = call.query.get("key").unwrap_or("").to_string();
    let page = io(move || {
        let live = live_state(&host);
        let running = match &live {
            Some(AgentLiveState::Running { agents }) => host.by_session(home.kind, agents),
            _ => IndexMap::new(),
        };
        let Some(project) = host
            .projects(&home)?
            .into_iter()
            .find(|project| project.key == key)
        else {
            return Err(WebError::Refused {
                status: StatusCode::NOT_FOUND,
                code: "no_such_project".into(),
                message: format!(
                    "{} has no sessions in that folder",
                    home.kind.display_name()
                ),
            });
        };
        let none = IndexMap::new();
        let sessions: Vec<JsonVal> = project
            .sessions
            .iter()
            .map(|session| {
                views::session(
                    session,
                    running.get(&session.id.to_lowercase()),
                    &none,
                    None,
                )
            })
            .collect();
        Ok(obj! {
            "home" => views::home(&home),
            "canStart" => host.can_start(&home, live.as_ref()),
            "homeFolder" => views::home_folder(&home),
            "project" => views::project(&project),
            "sessions" => sessions,
        })
    })
    .await;
    handled(call, page.map(|page| Reply::json(StatusCode::OK, &page)))
}

/// What the message box completes: the commands and files the agent's CLI
/// offers, ranked as the agent's CLI ranks them. It only reads.
async fn complete(state: &Arc<WebState>, call: &Call) -> Reply {
    if let Some(answer) = denied(state, call, false) {
        return answer;
    }
    // Not `kind`: the path's {kind} is the agent's.
    let kind_of_word = call.query.get("type").map(str::to_string);
    let command = match kind_of_word.as_deref() {
        Some("command") => true,
        Some("file") => false,
        _ => {
            return Reply::fail(
                StatusCode::BAD_REQUEST,
                "Complete a command or a file",
                None,
            );
        }
    };
    let query = muxview_core::kt::take(call.query.get("word").unwrap_or(""), MAX_QUERY).to_string();
    let (host, home) = match target(state, call).await {
        Ok(target) => target,
        Err(answer) => return answer,
    };
    let id = call.param("id");
    let state = state.clone();
    let items = io(move || {
        let cwd = state.completions.folder(&host, &home, &id)?;
        if command {
            let commands = state.completions.commands(&host, &home, cwd.as_deref())?;
            Ok(muxview_core::AgentCompletion::command_items(
                &commands,
                &query,
                home.kind,
                muxview_core::AgentCompletion::LIMIT,
            ))
        } else {
            let folder = cwd.ok_or(WebError::NoFolder)?;
            let files = state.completions.host_files(&host, &folder, &query)?;
            Ok(muxview_core::AgentCompletion::file_items(
                &files,
                &query,
                home.kind,
                muxview_core::AgentCompletion::LIMIT,
            ))
        }
    })
    .await;
    handled(
        call,
        items.map(|items| {
            let rows: Vec<JsonVal> = items.iter().map(Completions::row).collect();
            Reply::json(StatusCode::OK, &obj! { "items" => rows })
        }),
    )
}

/// The next message Claude Code suggests in its empty box.
async fn suggestion(state: &WebState, call: &Call) -> Reply {
    if let Some(answer) = denied(state, call, false) {
        return answer;
    }
    let (host, home) = match target(state, call).await {
        Ok(target) => target,
        Err(answer) => return answer,
    };
    let id = call.param("id");
    let suggestion = io(move || match host.agent(home.kind, &id) {
        Some(agent) => Ok(host.remote.prompt_suggestion(&agent)?),
        None => Ok(None),
    })
    .await;
    handled(
        call,
        suggestion
            .map(|suggestion| Reply::json(StatusCode::OK, &obj! { "suggestion" => suggestion })),
    )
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
