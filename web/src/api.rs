//! The page's API.

use std::sync::Arc;
use std::time::Duration;

use http::{Method, StatusCode};
use indexmap::{IndexMap, IndexSet};
use muxview_core::json::Json;
use muxview_core::{
    AgentError, AgentFolders, AgentHome, AgentKind, AgentLiveState, AgentPath, AgentResumed,
    AgentScreens, AgentSession, AgentSessionScan, AgentStartOptions, ClaudeScreens,
    ClaudeScreensSideQuestion, CodexCommandOutput, CodexNewSession, HerdrAgentStatus,
};

use crate::auth::Auth;
use crate::completions::Completions;
use crate::drafts::Drafts;
use crate::hosts::{Host, Hosts, ListLive};
use crate::http::{self as web, Query, Reply, Request};
use crate::streams::{SessionStream, SessionStreams, SseEvent};
use crate::switching::{self, Switches};
use crate::{obj, setup, statics, views};

/// Everything the server shares between calls.
pub struct WebState {
    pub hosts: Hosts,
    pub auth: Auth,
    pub streams: SessionStreams,
    pub switches: Arc<Switches>,
    pub completions: Completions,
    pub drafts: Drafts,
}

impl WebState {
    pub fn new(hosts: Hosts, auth: Auth) -> WebState {
        WebState {
            hosts,
            auth,
            streams: SessionStreams::default(),
            switches: Arc::default(),
            completions: Completions::default(),
            drafts: Drafts::new(None),
        }
    }

    /// The drafts kept in `drafts` instead of for as long as the server runs.
    pub fn with_drafts(mut self, drafts: Drafts) -> WebState {
        self.drafts = drafts;
        self
    }
}

/// The longest message the page sends, in UTF-16 units.
const MAX_MESSAGE: usize = 200_000;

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
    Folders,
    MakeFolder,
    Project,
    Complete,
    Suggestion,
    Events,
    Earlier,
    Send,
    Keys,
    Integration,
    Stop,
    TookBack,
    StatusLines,
    Continue,
    Search,
    Setup,
    Documents,
    Document,
    CreateDocument,
    SaveDocument,
    DeleteDocument,
    File,
    SaveFile,
    SaveSetting,
    Permissions,
    SavePermissions,
    Choices,
    Settings,
    Switch,
    Answer,
    Restart,
    Picker,
    Pick,
    ClosePicker,
    Resumable,
    Resume,
    Attachments,
    Drafts,
    SaveDraft,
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
        "/api/hosts/{host}/agents/{kind}/folders",
        Endpoint::Folders,
    ),
    (
        Method::POST,
        "/api/hosts/{host}/agents/{kind}/folders",
        Endpoint::MakeFolder,
    ),
    (
        Method::GET,
        "/api/hosts/{host}/agents/{kind}/sessions/{id}/complete",
        Endpoint::Complete,
    ),
    (
        Method::GET,
        "/api/hosts/{host}/agents/{kind}/sessions/{id}/resume",
        Endpoint::Resumable,
    ),
    (
        Method::POST,
        "/api/hosts/{host}/agents/{kind}/sessions/{id}/resume",
        Endpoint::Resume,
    ),
    (
        Method::GET,
        "/api/hosts/{host}/agents/{kind}/sessions/{id}/suggestion",
        Endpoint::Suggestion,
    ),
    (
        Method::GET,
        "/api/hosts/{host}/agents/{kind}/sessions/{id}/events",
        Endpoint::Events,
    ),
    (
        Method::POST,
        "/api/streams/{stream}/earlier",
        Endpoint::Earlier,
    ),
    (
        Method::POST,
        "/api/hosts/{host}/agents/{kind}/sessions/{id}/send",
        Endpoint::Send,
    ),
    (
        Method::POST,
        "/api/hosts/{host}/agents/{kind}/sessions/{id}/keys",
        Endpoint::Keys,
    ),
    (
        Method::POST,
        "/api/hosts/{host}/agents/{kind}/sessions/{id}/integration",
        Endpoint::Integration,
    ),
    (
        Method::POST,
        "/api/hosts/{host}/agents/{kind}/sessions/{id}/stop",
        Endpoint::Stop,
    ),
    (
        Method::POST,
        "/api/hosts/{host}/agents/{kind}/sessions/{id}/took-back",
        Endpoint::TookBack,
    ),
    (
        Method::GET,
        "/api/hosts/{host}/agents/{kind}/sessions/{id}/status-lines",
        Endpoint::StatusLines,
    ),
    (
        Method::POST,
        "/api/hosts/{host}/agents/{kind}/sessions/{id}/continue",
        Endpoint::Continue,
    ),
    (
        Method::GET,
        "/api/hosts/{host}/agents/{kind}/search",
        Endpoint::Search,
    ),
    (
        Method::GET,
        "/api/hosts/{host}/agents/{kind}/setup",
        Endpoint::Setup,
    ),
    (
        Method::GET,
        "/api/hosts/{host}/agents/{kind}/documents/{doc}",
        Endpoint::Documents,
    ),
    (
        Method::GET,
        "/api/hosts/{host}/agents/{kind}/documents/{doc}/one",
        Endpoint::Document,
    ),
    (
        Method::POST,
        "/api/hosts/{host}/agents/{kind}/documents/{doc}",
        Endpoint::CreateDocument,
    ),
    (
        Method::PUT,
        "/api/hosts/{host}/agents/{kind}/documents/{doc}",
        Endpoint::SaveDocument,
    ),
    (
        Method::DELETE,
        "/api/hosts/{host}/agents/{kind}/documents/{doc}",
        Endpoint::DeleteDocument,
    ),
    (
        Method::GET,
        "/api/hosts/{host}/agents/{kind}/file",
        Endpoint::File,
    ),
    (
        Method::PUT,
        "/api/hosts/{host}/agents/{kind}/file",
        Endpoint::SaveFile,
    ),
    (
        Method::PUT,
        "/api/hosts/{host}/agents/{kind}/settings/{setting}",
        Endpoint::SaveSetting,
    ),
    (
        Method::GET,
        "/api/hosts/{host}/agents/{kind}/permissions",
        Endpoint::Permissions,
    ),
    (
        Method::PUT,
        "/api/hosts/{host}/agents/{kind}/permissions",
        Endpoint::SavePermissions,
    ),
    (
        Method::GET,
        "/api/hosts/{host}/agents/{kind}/choices",
        Endpoint::Choices,
    ),
    (
        Method::GET,
        "/api/hosts/{host}/agents/{kind}/sessions/{id}/settings",
        Endpoint::Settings,
    ),
    (
        Method::POST,
        "/api/hosts/{host}/agents/{kind}/sessions/{id}/switch",
        Endpoint::Switch,
    ),
    (
        Method::POST,
        "/api/hosts/{host}/agents/{kind}/sessions/{id}/answer",
        Endpoint::Answer,
    ),
    (
        Method::POST,
        "/api/hosts/{host}/agents/{kind}/sessions/{id}/restart",
        Endpoint::Restart,
    ),
    (
        Method::POST,
        "/api/hosts/{host}/agents/{kind}/sessions/{id}/picker",
        Endpoint::Picker,
    ),
    (
        Method::POST,
        "/api/hosts/{host}/agents/{kind}/sessions/{id}/picker/pick",
        Endpoint::Pick,
    ),
    (
        Method::POST,
        "/api/hosts/{host}/agents/{kind}/sessions/{id}/picker/close",
        Endpoint::ClosePicker,
    ),
    (
        Method::POST,
        "/api/hosts/{host}/agents/{kind}/attachments",
        Endpoint::Attachments,
    ),
    (Method::GET, "/api/drafts", Endpoint::Drafts),
    (
        Method::PUT,
        "/api/drafts/{host}/{kind}/{session}",
        Endpoint::SaveDraft,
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

    pub fn header(&self, name: &str) -> Option<String> {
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
        Some(Endpoint::Folders) => folders(state, &call).await,
        Some(Endpoint::MakeFolder) => make_folder(state, call).await,
        Some(Endpoint::Project) => project(state, &call).await,
        Some(Endpoint::Complete) => complete(state, &call).await,
        Some(Endpoint::Suggestion) => suggestion(state, &call).await,
        Some(Endpoint::Events) => events(state, &call).await,
        Some(Endpoint::Earlier) => earlier(state, call).await,
        Some(Endpoint::Send) => send(state, call).await,
        Some(Endpoint::Keys) => keys(state, call).await,
        Some(Endpoint::Integration) => integration(state, &call).await,
        Some(Endpoint::Stop) => stop(state, call).await,
        Some(Endpoint::TookBack) => took_back(state, call).await,
        Some(Endpoint::StatusLines) => status_lines(state, &call).await,
        Some(Endpoint::Continue) => continue_session(state, call).await,
        Some(Endpoint::Search) => crate::searching::search(state, &call).await,
        Some(Endpoint::Setup) => setup::setup(state, &call).await,
        Some(Endpoint::Documents) => setup::documents(state, &call).await,
        Some(Endpoint::Document) => setup::document(state, &call).await,
        Some(Endpoint::CreateDocument) => setup::create_document(state, call).await,
        Some(Endpoint::SaveDocument) => setup::save_document(state, call).await,
        Some(Endpoint::DeleteDocument) => setup::delete_document(state, &call).await,
        Some(Endpoint::File) => setup::file(state, &call).await,
        Some(Endpoint::SaveFile) => setup::save_file(state, call).await,
        Some(Endpoint::SaveSetting) => setup::save_setting(state, call).await,
        Some(Endpoint::Permissions) => setup::permissions(state, &call).await,
        Some(Endpoint::SavePermissions) => setup::save_permissions(state, call).await,
        Some(Endpoint::Choices) => switching::choices(state, &call).await,
        Some(Endpoint::Settings) => switching::settings(state, &call).await,
        Some(Endpoint::Switch) => switching::switch(state, call).await,
        Some(Endpoint::Answer) => switching::answer(state, call).await,
        Some(Endpoint::Restart) => switching::restart(state, call).await,
        Some(Endpoint::Picker) => switching::picker(state, call).await,
        Some(Endpoint::Pick) => switching::pick(state, call).await,
        Some(Endpoint::ClosePicker) => switching::close_picker(state, &call).await,
        Some(Endpoint::Resumable) => resumable(state, &call).await,
        Some(Endpoint::Resume) => resume(state, call).await,
        Some(Endpoint::Attachments) => crate::attachments::attachments(state, call).await,
        Some(Endpoint::Drafts) => drafts(state, &call),
        Some(Endpoint::SaveDraft) => save_draft(state, call).await,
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
        Ok(Some(file)) => Reply::file(file.bytes, file.content_type, file.cache_control),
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
        .and_then(|body| body.get("token").map(|token| token.text()))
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

/// What was typed and not sent, in every conversation: every browser finds
/// the same.
fn drafts(state: &WebState, call: &Call) -> Reply {
    if let Some(answer) = denied(state, call, false) {
        return answer;
    }
    Reply::json(StatusCode::OK, &obj! { "drafts" => state.drafts.all() })
}

/// One conversation's draft, as its message box holds it; a blank box keeps
/// none.
async fn save_draft(state: &WebState, mut call: Call) -> Reply {
    if let Some(answer) = denied(state, &call, true) {
        return answer;
    }
    let host = call.param("host");
    if state.hosts.get(&host).is_none() {
        return Reply::fail(StatusCode::NOT_FOUND, &format!("No host {host}"), None);
    }
    let key = Drafts::key(&host, &call.param("kind"), &call.param("session"));
    if key.len() > Drafts::MAX_KEY {
        return Reply::fail(
            StatusCode::BAD_REQUEST,
            "The session's id is too long",
            None,
        );
    }
    let body = body(&mut call).await;
    let Some(text) = body
        .as_ref()
        .and_then(|body| body.get("text"))
        .and_then(Json::as_str)
    else {
        return Reply::fail(StatusCode::BAD_REQUEST, "No text", None);
    };
    if text.encode_utf16().count() > MAX_MESSAGE {
        return Reply::fail(StatusCode::PAYLOAD_TOO_LARGE, "The draft is too long", None);
    }
    let at = state.drafts.set(&key, text);
    Reply::json(StatusCode::OK, &obj! { "at" => at })
}

fn missing_header() -> Reply {
    let message = format!("Missing the {} header", Auth::HEADER);
    Reply::fail(StatusCode::FORBIDDEN, &message, None)
}

/// None when the call may go on; otherwise the answer that turns it away.
pub(crate) fn denied(state: &WebState, call: &Call, mutating: bool) -> Option<Reply> {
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
pub(crate) fn host(state: &WebState, call: &Call) -> Result<Arc<Host>, Reply> {
    state
        .hosts
        .get(&call.param("host"))
        .cloned()
        .ok_or_else(|| Reply::fail(StatusCode::NOT_FOUND, "No host by that name", None))
}

/// The host and the agent's folder the path names, or the answer that
/// says why there is none.
pub(crate) async fn target(state: &WebState, call: &Call) -> Result<(Arc<Host>, AgentHome), Reply> {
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
pub(crate) async fn body(call: &mut Call) -> Option<Json> {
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
            WebError::UnknownFolder => "A session starts in a folder's full path.".to_string(),
            WebError::NoFolder => {
                "The session's folder is not known, so there are no files to offer.".to_string()
            }
            WebError::Refused { message, .. } => message.clone(),
        }
    }
}

pub type WebResult<T> = Result<T, WebError>;

/// The answer for a call that failed.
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

/// The reply for a call, or its failure's answer.
pub(crate) fn handled(call: &Call, result: WebResult<Reply>) -> Reply {
    result.unwrap_or_else(|error| failed(call, error))
}

/// Runs blocking work (SSH, the agent core) off the server's threads. A
/// panic, such as one from a core function, comes back as an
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

/// Runs two blocking reads at once, `first` on a thread of its own: a host
/// runs each command on a channel of its own, so neither waits for the
/// other. A session list waited for its logs and then for Herdr.
pub(crate) fn together<A: Send, B>(
    first: impl FnOnce() -> A + Send,
    second: impl FnOnce() -> B,
) -> (A, B) {
    std::thread::scope(|scope| {
        let first = scope.spawn(first);
        let second = second();
        (
            first
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic)),
            second,
        )
    })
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
fn list_state(host: &Host, state: Option<&AgentLiveState>, live: Option<&ListLive>) -> Json {
    let others: Vec<Json> = live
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
fn plus(base: Json, more: Json) -> Json {
    match (base, more) {
        (Json::Object(mut base), Json::Object(more)) => {
            base.extend(more);
            Json::Object(base)
        }
        (base, _) => base,
    }
}

/// Herdr's live state, when the host keeps sessions running there; None
/// when Herdr is off or did not answer.
pub(crate) fn live_state(host: &Host) -> Option<AgentLiveState> {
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

/// The permissions, model, effort and Ultracode the page picked for a new
/// process, as it sent them.
fn picked_options(body: Option<&Json>) -> AgentStartOptions {
    let field = |key: &str| body.and_then(|body| body.get(key));
    let pick = |key: &str| {
        field(key)
            .map(|value| value.text())
            .filter(|value| !value.is_empty())
    };
    AgentStartOptions {
        mode: pick("mode"),
        effort: pick("effort"),
        model: pick("model"),
        ultracode: field("ultracode").and_then(Json::as_bool) == Some(true),
    }
}

/// What the page picked for a new process, as the agent takes it; what it
/// does not know is left out. Codex's and Grok Build's picks are checked
/// against the list each keeps. Blocking.
pub(crate) fn start_options(
    host: &Host,
    home: &AgentHome,
    body: Option<&Json>,
) -> AgentStartOptions {
    let options = picked_options(body);
    if options == AgentStartOptions::default() {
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
            let agents: Vec<Json> = match &live {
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
            let (state, sessions) = together(|| live_state(&host), || host.sessions(&home));
            let sessions = sessions?;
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
        let rows: Vec<Json> = sessions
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
        let mut rows = muxview_core::json::JsonObject::new();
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
        // The folders are the Projects tab's newest ones, their logs read
        // where they were not yet. Taken from the sessions whose titles the
        // list had read, they were three of ten.
        let (live, projects) = together(
            || live_state(&host),
            || host.projects(&home, views::FORM_FOLDERS),
        );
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
            "projects" => views::projects(&projects?, keep.as_deref()),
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
                .map(|cwd| cwd.text())
                .filter(|cwd| !cwd.is_empty());
            // A folder the agent has worked in, the home folder, or another
            // one on the host, picked on the page (`folders`).
            let project = match &asked {
                Some(cwd) => AgentSessionScan::projects(&host.sessions(&home)?)
                    .into_iter()
                    .find(|project| project.cwd.as_deref() == Some(cwd.as_str())),
                None => None,
            };
            let picked = asked
                .as_ref()
                .filter(|cwd| **cwd != home_folder && project.is_none());
            if let Some(cwd) = picked {
                if !cwd.starts_with('/') {
                    return Err(WebError::UnknownFolder);
                }
                // One that is not there, or not to be read, says so.
                host.remote.folders(cwd)?;
            }
            let name = project
                .map(|project| project.name)
                .or_else(|| picked.map(|cwd| AgentPath::last_component(cwd)))
                .unwrap_or_else(|| home.kind.display_name().to_string());
            let cwd = asked.unwrap_or(home_folder);
            let label = take_utf16(&name, 24);
            let options = start_options(&host, &home, body.as_ref());
            Ok(host
                .remote
                .start(home.kind, &cwd, &label, None, None, &options)?)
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
        .and_then(|body| body.get("ids")?.as_array().map(<[Json]>::to_vec))
        .unwrap_or_default()
        .iter()
        .map(Json::text)
        .collect();
    let found = io(move || {
        let (live, found) = together(|| host.live_agents(home.kind), || host.details(&home, &ids));
        let found = found?;
        let names = views::project_names(&host.known(&home)?);
        let rows: Vec<Json> = found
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

/// `take(n)` counted in UTF-16 units: a character cut in
/// half becomes `?`, as a UTF-8 encoder writes the half left over.
pub(crate) fn take_utf16(text: &str, n: usize) -> String {
    let mut taken = String::new();
    let mut units = 0;
    for c in text.chars() {
        let width = c.len_utf16();
        if units + width > n {
            if units < n {
                taken.push('?');
            }
            break;
        }
        units += width;
        taken.push(c);
    }
    taken
}

/// The stream the body names, if it shows this session.
pub(crate) fn shown_stream(
    state: &WebState,
    body: Option<&Json>,
    host: &Host,
    kind: AgentKind,
    id: &str,
) -> Option<Arc<SessionStream>> {
    let named = body?.get("stream")?.text();
    state
        .streams
        .get(&named)
        .filter(|stream| stream.shows(&host.config.id, kind, id))
}

// A browser that connects again names the stream it had: the same
// conversation goes on, with its earlier text and its messages on their way.
async fn events(state: &Arc<WebState>, call: &Call) -> Reply {
    if let Some(answer) = denied(state, call, false) {
        return answer;
    }
    let (host, home) = match target(state, call).await {
        Ok(target) => target,
        Err(answer) => return answer,
    };
    let resume = call.header("Last-Event-ID");
    let id = call.param("id");
    let opened = {
        let (state, host) = (state.clone(), host.clone());
        tokio::task::spawn_blocking(move || {
            state.streams.open(&host, &home, &id, resume.as_deref())
        })
        .await
    };
    let (stream, generation) = match opened {
        Ok(opened) => opened,
        Err(error) => return Reply::plain(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string()),
    };
    let (sender, receiver) = tokio::sync::mpsc::channel::<bytes::Bytes>(16);
    let state = state.clone();
    tokio::spawn(async move {
        let hello = obj! { "stream" => &stream.id, "host" => &host.config.name }.to_string();
        let hello = SseEvent::with_id("hello", hello, &stream.id);
        let mut quiet = 0u32;
        // The first look follows the hello at once; only then does the stream
        // wait.
        let mut gone = sender.send(bytes::Bytes::from(hello.text())).await.is_err();
        while !gone {
            let looked = {
                let stream = stream.clone();
                io(move || Ok(stream.look(generation)?)).await
            };
            let events = match looked {
                Ok(Some(events)) => events,
                // A newer connection took the stream.
                Ok(None) => break,
                Err(error) => vec![SseEvent::new(
                    "problem",
                    obj! { "error" => error.message() }.to_string(),
                )],
            };
            let mut text: String = events.iter().map(SseEvent::text).collect();
            // A comment now and then keeps proxies from closing a quiet stream.
            if events.is_empty() {
                quiet += 1;
                if quiet.is_multiple_of(10) {
                    text.push_str(": still here\n\n");
                }
            }
            if !text.is_empty() && sender.send(bytes::Bytes::from(text)).await.is_err() {
                break;
            }
            let pause = stream.pause();
            tokio::select! {
                _ = tokio::time::timeout(pause, stream.wake.notified()) => {}
                // The page went away while the stream waited.
                _ = sender.closed() => gone = true,
            }
        }
        state.streams.close(&stream, generation);
    });
    Reply::stream(
        StatusCode::OK,
        &[("cache-control", "no-store"), ("x-accel-buffering", "no")],
        "text/event-stream; charset=UTF-8",
        receiver,
    )
}

async fn earlier(state: &WebState, mut call: Call) -> Reply {
    if let Some(answer) = denied(state, &call, true) {
        return answer;
    }
    let Some(stream) = state.streams.get(&call.param("stream")) else {
        return Reply::fail(
            StatusCode::NOT_FOUND,
            "That conversation is no longer open",
            None,
        );
    };
    // Find asks for the stretch that holds its words; the "earlier" event
    // answers.
    let matching = body(&mut call)
        .await
        .and_then(|body| body.get("matching").map(Json::text))
        .map(|matching| matching.trim().to_string())
        .filter(|matching| !matching.is_empty())
        .map(|matching| take_utf16(&matching, crate::searching::MAX_QUERY));
    stream.want_earlier(matching);
    Reply::json(StatusCode::OK, &obj! { "ok" => true })
}

/// Marks a message sent from the page as on its way if the call ends before
/// it is known whether it reached the agent: the log tells then.
struct SentIfCut(Option<(Arc<SessionStream>, i32)>);

impl SentIfCut {
    fn settle(&mut self) -> Option<(Arc<SessionStream>, i32)> {
        self.0.take()
    }
}

impl Drop for SentIfCut {
    fn drop(&mut self) {
        if let Some((stream, id)) = self.0.take() {
            stream.sent(id);
        }
    }
}

async fn send(state: &Arc<WebState>, mut call: Call) -> Reply {
    if let Some(answer) = denied(state, &call, true) {
        return answer;
    }
    let (host, home) = match target(state, &call).await {
        Ok(target) => target,
        Err(answer) => return answer,
    };
    let id = call.param("id");
    let body = body(&mut call).await;
    let text = body
        .as_ref()
        .and_then(|body| body.get("text"))
        .map(Json::text)
        .unwrap_or_default();
    if text.trim().is_empty() {
        return Reply::fail(StatusCode::BAD_REQUEST, "There is nothing to send", None);
    }
    if muxview_core::text::utf16_len(&text) > MAX_MESSAGE {
        return Reply::fail(StatusCode::BAD_REQUEST, "The message is too long", None);
    }
    let kind = home.kind;
    // The page's stream shows the message at once, as on its way, until the
    // log has it.
    let stream = shown_stream(state, body.as_ref(), &host, kind, &id);
    // Codex prints what its own commands (/status, /ps) show on its screen
    // only: the conversation there is read before and after.
    let command =
        stream.is_some() && kind == AgentKind::Codex && CodexCommandOutput::is_command(&text);
    let at = stream.as_ref().map_or(0, |stream| stream.entries());
    let added = stream.as_ref().map(|stream| {
        let nonce = body
            .as_ref()
            .and_then(|body| body.get("nonce"))
            .map(|nonce| take_utf16(&nonce.text(), 64))
            .filter(|nonce| !nonce.is_empty());
        stream.add(&text, nonce.as_deref())
    });
    if let Some(stream) = &stream {
        stream.wake.notify_one();
    }
    let sent_at = muxview_core::time::now_millis();
    let mut cut = SentIfCut(stream.clone().zip(added.map(|(outbox_id, _)| outbox_id)));
    let prompted = {
        let (host, text, id) = (host.clone(), text.clone(), id.clone());
        io(move || {
            let agent = host.agent(kind, &id)?.ok_or(WebError::NotRunning)?;
            let _keys = host.remote.keys_of(&agent);
            let before = if command {
                host.remote.codex_conversation(&agent).ok().flatten()
            } else {
                None
            };
            // The words go to the agent as typed: Herdr types them and
            // presses Enter.
            host.remote.prompt(&agent, &text)?;
            Ok((agent, before))
        })
        .await
    };
    let (agent, before) = match prompted {
        Ok(prompted) => {
            if let Some((stream, outbox_id)) = cut.settle() {
                stream.sent(outbox_id);
            }
            prompted
        }
        Err(error) => {
            if let Some((stream, outbox_id)) = cut.settle() {
                stream.unsent(outbox_id);
            }
            return failed(&call, error);
        }
    };
    if let Some(stream) = &stream {
        stream.note_sent(&text);
        // A /new or /clear from here: the page moves to the conversation it
        // begins.
        stream.follow_if_new(&agent, &text, sent_at);
        if command {
            let command = text.trim().to_string();
            let outbox_id = added.map(|(outbox_id, _)| outbox_id);
            stream.read_command_output(agent.clone(), command, before, outbox_id, at);
        }
        // Claude Code answers a side question in a panel on its screen, never
        // in its log.
        if kind == AgentKind::Claude && ClaudeScreens::is_side_question(&text) {
            stream.side_asked();
        }
    }
    state.streams.wake(&host.config.id, kind, &id);
    Reply::json(
        StatusCode::OK,
        &obj! { "ok" => true, "rev" => added.map(|(_, revision)| revision) },
    )
}

async fn keys(state: &Arc<WebState>, mut call: Call) -> Reply {
    if let Some(answer) = denied(state, &call, true) {
        return answer;
    }
    let (host, home) = match target(state, &call).await {
        Ok(target) => target,
        Err(answer) => return answer,
    };
    let id = call.param("id");
    let body = body(&mut call).await;
    let key = body
        .as_ref()
        .and_then(|body| body.get("key"))
        .map(Json::text)
        .unwrap_or_default();
    // A row of Claude Code's dialog drawn natively: its place in the list.
    let choice = body
        .as_ref()
        .and_then(|body| body.get("choice"))
        .and_then(|position| match position {
            Json::Number(position) => Some(*position as i32),
            _ => None,
        });
    let kind = home.kind;
    let stream = shown_stream(state, body.as_ref(), &host, kind, &id);
    let sent_at = muxview_core::time::now_millis();
    let pressed = {
        let (host, id) = (host.clone(), id.clone());
        io(move || {
            // Not while a switch has its picker up.
            let agent = host.agent(kind, &id)?.ok_or(WebError::NotRunning)?;
            let _keys = host.remote.keys_of(&agent);
            if let Some(position) = choice {
                // The keys that choice takes on the dialog as it stands now:
                // its digit, or the arrows from the marked row and Enter.
                let layout = if agent.status == HerdrAgentStatus::Blocked {
                    host.remote.dialog_read(&agent)?.layout
                } else {
                    views::unseen_dialog(kind, &host.remote.screen(&agent)?)
                }
                .ok_or(WebError::NoDialog)?;
                let picked = layout
                    .choices
                    .iter()
                    .find(|it| it.position == position)
                    .ok_or(WebError::NoDialog)?;
                let keys = layout.keys(picked);
                if keys.is_empty() {
                    return Err(WebError::NoDialog);
                }
                host.remote.send_keys(&agent, &keys)?;
                return Ok(());
            }
            let screen = if agent.status == HerdrAgentStatus::Blocked {
                None
            } else {
                Some(host.remote.screen(&agent)?)
            };
            // Claude Code's side-question panel (`/btw`), which Herdr calls
            // working: the keys its footer offers.
            let side = screen
                .as_deref()
                .filter(|_| kind == AgentKind::Claude)
                .and_then(ClaudeScreens::side_question);
            if let Some(side) = side {
                // Copy is done on the page.
                if key == ClaudeScreensSideQuestion::COPY_KEY
                    || !side.keys.iter().any(|offered| offered.key == key)
                {
                    return Err(WebError::NoDialog);
                }
                host.remote.send_keys(&agent, std::slice::from_ref(&key))?;
            } else {
                let dialog = match &screen {
                    Some(screen) => {
                        AgentScreens::idle_dialog(kind, screen).ok_or(WebError::NoDialog)?
                    }
                    None => host.remote.dialog(&agent)?,
                };
                // Only the keys the dialog's own buttons send.
                if !AgentScreens::dialog_keys(kind, &dialog)
                    .iter()
                    .any(|(_, offered)| *offered == key)
                {
                    return Err(WebError::NoDialog);
                }
                host.remote
                    .send_keys(&agent, &AgentScreens::keys_pressed(&key, kind, &dialog))?;
                // Under Codex's plan, "Yes, clear context and implement" begins
                // a new conversation, as `/new` does.
                if kind == AgentKind::Codex
                    && CodexNewSession::starts_fresh(&dialog, &key)
                    && let Some(stream) = &stream
                {
                    stream.follow_fresh_thread(&agent, sent_at);
                }
            }
            Ok(())
        })
        .await
    };
    if let Err(error) = pressed {
        return failed(&call, error);
    }
    state.streams.wake(&host.config.id, kind, &id);
    Reply::json(StatusCode::OK, &obj! { "ok" => true })
}

// Herdr's integration hook changes the agent's settings on the host: the
// page installs it only after the person has read what changes and said
// yes.
async fn integration(state: &WebState, call: &Call) -> Reply {
    if let Some(answer) = denied(state, call, true) {
        return answer;
    }
    let (host, home) = match target(state, call).await {
        Ok(target) => target,
        Err(answer) => return answer,
    };
    let kind = home.kind;
    if kind != AgentKind::Claude && kind != AgentKind::Codex {
        let message = format!("Herdr has no hook for {}", kind.display_name());
        return Reply::fail(StatusCode::BAD_REQUEST, &message, None);
    }
    let installed = {
        let host = host.clone();
        io(move || Ok(host.install_integration(kind)?)).await
    };
    if let Err(error) = installed {
        return failed(call, error);
    }
    state.streams.wake(&host.config.id, kind, &call.param("id"));
    Reply::json(StatusCode::OK, &obj! { "ok" => true })
}

async fn stop(state: &WebState, mut call: Call) -> Reply {
    if let Some(answer) = denied(state, &call, true) {
        return answer;
    }
    let (host, home) = match target(state, &call).await {
        Ok(target) => target,
        Err(answer) => return answer,
    };
    let id = call.param("id");
    let kind = home.kind;
    let body = body(&mut call).await;
    let stream = shown_stream(state, body.as_ref(), &host, kind, &id);
    let stopped = {
        let (host, id) = (host.clone(), id.clone());
        io(move || {
            let agent = host.agent(kind, &id)?.ok_or(WebError::NotRunning)?;
            Ok(host.remote.stop(&agent)?)
        })
        .await
    };
    if let Err(error) = stopped {
        return failed(&call, error);
    }
    // Claude Code puts a message stopped before its answer back in its own
    // box; the page's box gets it.
    if let Some(stream) = &stream {
        stream.stopped();
    }
    state.streams.wake(&host.config.id, kind, &id);
    Reply::json(StatusCode::OK, &obj! { "ok" => true })
}

// The page put the message the agent took back in its box: it is no longer
// on its way, nor in the conversation.
async fn took_back(state: &WebState, mut call: Call) -> Reply {
    if let Some(answer) = denied(state, &call, true) {
        return answer;
    }
    let (host, home) = match target(state, &call).await {
        Ok(target) => target,
        Err(answer) => return answer,
    };
    let id = call.param("id");
    let body = body(&mut call).await;
    let stream = shown_stream(state, body.as_ref(), &host, home.kind, &id);
    let text = body
        .as_ref()
        .and_then(|body| body.get("text"))
        .map(Json::text)
        .unwrap_or_default();
    let Some(stream) = stream.filter(|_| !text.trim().is_empty()) else {
        return Reply::fail(StatusCode::BAD_REQUEST, "Nothing was taken back", None);
    };
    stream.took_back(&text);
    Reply::json(StatusCode::OK, &obj! { "ok" => true })
}

// What the terminal shows around the agent's box (Claude Code's status line
// and mode, Codex's footer), or its last lines while a dialog or a menu is in
// the box's place, for the title's menu. No lines: the terminal is blank.
async fn status_lines(state: &WebState, call: &Call) -> Reply {
    if let Some(answer) = denied(state, call, false) {
        return answer;
    }
    let (host, home) = match target(state, call).await {
        Ok(target) => target,
        Err(answer) => return answer,
    };
    let id = call.param("id");
    let lines = io(move || {
        let agent = host.agent(home.kind, &id)?.ok_or(WebError::NotRunning)?;
        Ok(AgentScreens::status_lines(
            home.kind,
            &host.remote.screen(&agent)?,
        ))
    })
    .await;
    handled(
        call,
        lines.map(|lines| Reply::json(StatusCode::OK, &obj! { "lines" => lines })),
    )
}

async fn continue_session(state: &WebState, mut call: Call) -> Reply {
    if let Some(answer) = denied(state, &call, true) {
        return answer;
    }
    let (host, home) = match target(state, &call).await {
        Ok(target) => target,
        Err(answer) => return answer,
    };
    let id = call.param("id");
    let body = body(&mut call).await;
    let started = {
        let (host, home, id) = (host.clone(), home.clone(), id.clone());
        io(move || {
            let session = host.remote.session(&home, &id)?;
            let cwd = match session.as_ref().and_then(|session| session.cwd.clone()) {
                Some(cwd) => cwd,
                None => {
                    let found = host.remote.run("printf %s \"$HOME\"", 10)?;
                    if found.trim().is_empty() {
                        "/".to_string()
                    } else {
                        found
                    }
                }
            };
            let title = session
                .as_ref()
                .and_then(AgentSession::display_title)
                .unwrap_or_else(|| home.kind.display_name().to_string());
            let label = take_utf16(&title, 24);
            let options = start_options(&host, &home, body.as_ref());
            let started = host
                .remote
                .start(home.kind, &cwd, &label, Some(&id), None, &options)?;
            host.opened(home.kind, &id, &started);
            host.forget_closed_idle(home.kind, &id);
            Ok(started)
        })
        .await
    };
    let started = match started {
        Ok(started) => started,
        Err(error) => return failed(&call, error),
    };
    state.streams.wake(&host.config.id, home.kind, &id);
    let reply = Reply::json(StatusCode::OK, &obj! { "agent" => views::agent(&started) });
    tokio::task::spawn_blocking(move || {
        let keep: IndexSet<String> = [started.id(), id].into_iter().collect();
        let _ = host.close_idle_tabs(&home, &keep, true);
    });
    reply
}

/// What `/resume` offers in the page's conversation: the folder's other
/// sessions, those that hold `words`.
async fn resumable(state: &WebState, call: &Call) -> Reply {
    if let Some(answer) = denied(state, call, false) {
        return answer;
    }
    let (host, home) = match target(state, call).await {
        Ok(target) => target,
        Err(answer) => return answer,
    };
    let named = obj! { "stream" => call.query.get("stream") };
    let id = call.param("id");
    let Some(stream) = shown_stream(state, Some(&named), &host, home.kind, &id) else {
        return failed(call, WebError::NotRunning);
    };
    let words = call.query.get("words").unwrap_or_default().to_string();
    let limit = call
        .query
        .get("limit")
        .and_then(|limit| limit.parse::<usize>().ok())
        .map_or(RESUMABLE, |limit| limit.clamp(1, MAX_RESUMABLE));
    let found = io(move || {
        let found = stream.conversation.resumable(&words, limit)?;
        let rows: Vec<Json> = found
            .sessions
            .iter()
            .map(|session| {
                let agent = found.running.get(&session.id.to_lowercase());
                views::session(session, agent, &IndexMap::new(), None)
            })
            .collect();
        Ok(obj! { "sessions" => rows, "more" => found.more })
    })
    .await;
    match found {
        Ok(found) => Reply::json(StatusCode::OK, &found),
        Err(error) => failed(call, error),
    }
}

/// How many sessions `resumable` gives when the page names no number, and
/// the most it gives.
const RESUMABLE: usize = 50;
const MAX_RESUMABLE: usize = 1_000;

/// Goes back to the session picked from `resumable`, or named after
/// `/resume`. `here`: in the conversation's own terminal, and its stream
/// says `moved`; else the page opens that session by itself.
async fn resume(state: &WebState, mut call: Call) -> Reply {
    if let Some(answer) = denied(state, &call, true) {
        return answer;
    }
    let (host, home) = match target(state, &call).await {
        Ok(target) => target,
        Err(answer) => return answer,
    };
    let id = call.param("id");
    let body = body(&mut call).await;
    let picked = body
        .as_ref()
        .and_then(|body| body.get("session"))
        .map(Json::text)
        .unwrap_or_default();
    let Some(stream) = shown_stream(state, body.as_ref(), &host, home.kind, &id) else {
        return failed(&call, WebError::NotRunning);
    };
    let resumed = {
        let (stream, picked) = (stream.clone(), picked.clone());
        io(move || {
            let agent = host.agent(home.kind, &id)?;
            Ok(stream.conversation.resume(agent.as_ref(), &picked)?)
        })
        .await
    };
    stream.wake.notify_one();
    match resumed {
        Ok(resumed) => Reply::json(
            StatusCode::OK,
            &obj! { "here" => resumed == AgentResumed::Here, "id" => picked.to_lowercase() },
        ),
        Err(error) => failed(&call, error),
    }
}

/// Whether the page came over HTTPS, as a proxy in front says.
fn over_https(call: &Call) -> bool {
    let first = |header: Option<String>| {
        header.map(|value| value.split(',').next().unwrap_or("").to_string())
    };
    if let Some(proto) = first(call.header("x-forwarded-proto"))
        && proto.trim().eq_ignore_ascii_case("https")
    {
        return true;
    }
    first(call.header("forwarded")).is_some_and(|element| {
        element
            .split(';')
            .any(|part| part.trim().eq_ignore_ascii_case("proto=https"))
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
        let (live, projects) = together(|| live_state(&host), || host.projects(&home, usize::MAX));
        let projects = projects?;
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

/// The folders in one folder of the host, for starting a session where the
/// agent has not worked yet: the query's `path`, or the login's home.
async fn folders(state: &WebState, call: &Call) -> Reply {
    if let Some(answer) = denied(state, call, false) {
        return answer;
    }
    let (host, home) = match target(state, call).await {
        Ok(target) => target,
        Err(answer) => return answer,
    };
    let asked = call.query.get("path").map(str::to_string);
    let listed = io(move || {
        let home_folder = views::home_folder(&home);
        let path = asked
            .filter(|path| path.starts_with('/'))
            .unwrap_or_else(|| home_folder.clone());
        let folders = host.remote.folders(&path)?;
        Ok(obj! {
            "path" => &path,
            "parent" => AgentFolders::parent(&path),
            "homeFolder" => home_folder,
            "folders" => folders
                .iter()
                .map(|folder| obj! { "name" => &folder.name, "path" => &folder.path })
                .collect::<Vec<_>>(),
        })
    })
    .await;
    handled(call, listed.map(|page| Reply::json(StatusCode::OK, &page)))
}

/// Makes a folder in `parent` for a new session.
async fn make_folder(state: &WebState, mut call: Call) -> Reply {
    if let Some(answer) = denied(state, &call, true) {
        return answer;
    }
    let (host, _) = match target(state, &call).await {
        Ok(target) => target,
        Err(answer) => return answer,
    };
    let body = body(&mut call).await;
    let text = |key: &str| {
        body.as_ref()
            .and_then(|body| body.get(key))
            .map(|value| value.text())
            .unwrap_or_default()
    };
    let (parent, name) = (text("parent"), text("name"));
    let made = io(move || {
        if !parent.starts_with('/') {
            return Err(WebError::UnknownFolder);
        }
        Ok(host.remote.make_folder(&parent, &name)?)
    })
    .await;
    handled(
        &call,
        made.map(|path| Reply::json(StatusCode::OK, &obj! { "path" => path })),
    )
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
        let (live, projects) = together(|| live_state(&host), || host.projects(&home, usize::MAX));
        let running = match &live {
            Some(AgentLiveState::Running { agents }) => host.by_session(home.kind, agents),
            _ => IndexMap::new(),
        };
        let Some(project) = projects?.into_iter().find(|project| project.key == key) else {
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
        let sessions: Vec<Json> = project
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
    let query = take_utf16(call.query.get("word").unwrap_or(""), MAX_QUERY);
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
            let rows: Vec<Json> = items.iter().map(Completions::row).collect();
            Reply::json(StatusCode::OK, &obj! { "items" => rows })
        }),
    )
}

/// The next message Claude Code or Grok Build suggests in its empty box.
async fn suggestion(state: &WebState, call: &Call) -> Reply {
    if let Some(answer) = denied(state, call, false) {
        return answer;
    }
    let (host, home) = match target(state, call).await {
        Ok(target) => target,
        Err(answer) => return answer,
    };
    let id = call.param("id");
    let suggestion = io(move || match host.agent(home.kind, &id)? {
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
    fn a_start_takes_what_the_page_picked() {
        let picked = |body: &str| picked_options(Some(&Json::parse(body).unwrap()));
        assert_eq!(
            AgentStartOptions {
                mode: Some("plan".into()),
                effort: Some("max".into()),
                model: Some("opus".into()),
                ultracode: true,
            },
            picked(r#"{"mode":"plan","model":"opus","effort":"max","ultracode":true}"#)
        );
        // Ultracode alone is a pick too.
        let ultracode = AgentStartOptions {
            ultracode: true,
            ..AgentStartOptions::default()
        };
        assert_eq!(ultracode, picked(r#"{"ultracode":true}"#));
        // What was not picked is empty or missing, as a page of the version
        // before sends it.
        let none = AgentStartOptions::default();
        assert_eq!(none, picked(r#"{"mode":"","effort":"","ultracode":false}"#));
        assert_eq!(none, picked(r#"{"ultracode":"true"}"#));
        assert_eq!(none, picked("{}"));
        assert_eq!(none, picked_options(None));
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
