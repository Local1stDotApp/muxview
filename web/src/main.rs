use std::path::PathBuf;
use std::process::exit;
use std::sync::Arc;

use muxview_web::api::{self, WebState};
use muxview_web::auth::Auth;
use muxview_web::config::WebConfig;
use muxview_web::drafts::Drafts;
use muxview_web::hosts::Hosts;
use muxview_web::http;
use muxview_web::idle_tabs;
use muxview_web::known_hosts::KnownHostsFile;
use tokio::net::TcpListener;
use tokio::signal::unix::{SignalKind, signal};

fn main() {
    let config = match WebConfig::from_environment() {
        Ok(config) => config,
        Err(error) => {
            eprintln!("muxview-web: {error}");
            exit(2);
        }
    };
    let token = config.token.clone().unwrap_or_else(|| {
        // Like a notebook server: without a token set, one is made for this
        // run and printed, so the person can sign in.
        let token = Auth::random_token();
        println!("No MUXVIEW_TOKEN set. Sign in with this token, valid until the server stops:");
        println!("    {token}");
        token
    });
    let data = PathBuf::from(&config.data_dir);
    let hosts = Hosts::new(
        &config.hosts,
        Arc::new(KnownHostsFile::new(data.join("known_hosts"))),
    );
    let ids: Vec<&str> = config.hosts.iter().map(|host| host.id.as_str()).collect();
    println!(
        "Muxview web on http://{}:{}, hosts: {}",
        config.bind,
        config.port,
        ids.join(", ")
    );
    let state = Arc::new(
        WebState::new(hosts, Auth::new(&token, Some(data.join("sessions"))))
            .with_drafts(Drafts::new(Some(data.join("drafts.json")))),
    );
    let runtime = match tokio::runtime::Runtime::new() {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("muxview-web: can't start: {error}");
            exit(1);
        }
    };
    let code = runtime.block_on(run(config, state.clone()));
    state.hosts.close();
    exit(code);
}

/// Serves until a signal asks the server to stop; the exit code the JVM
/// gives for that signal.
async fn run(config: WebConfig, state: Arc<WebState>) -> i32 {
    let Ok(port) = u16::try_from(config.port) else {
        eprintln!("muxview-web: port out of range: {}", config.port);
        return 1;
    };
    let listener = match TcpListener::bind((config.bind.as_str(), port)).await {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!(
                "muxview-web: can't listen on {}:{port}: {error}",
                config.bind
            );
            return 1;
        }
    };
    let (Ok(mut terminate), Ok(mut interrupt)) = (
        signal(SignalKind::terminate()),
        signal(SignalKind::interrupt()),
    ) else {
        eprintln!("muxview-web: can't watch for signals");
        return 1;
    };
    tokio::spawn(idle_tabs::close_idle_tabs(state.clone(), idle_tabs::EVERY));
    tokio::select! {
        () = http::serve(listener, api::handler(state)) => 0,
        _ = terminate.recv() => 143,
        _ = interrupt.recv() => 130,
    }
}
