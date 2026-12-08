//! Closes the Herdr tabs Muxview opened (named as XFiles names its own, so
//! each tidies up after the other) once their agents have sat idle past the
//! prompt cache. XFiles' apps can do it only while they are open; the
//! server is always up, so it looks every few minutes. A session a page
//! shows is left alone, and a tab Muxview did not open is never closed. A
//! port of IdleTabs.kt.

use std::sync::Arc;
use std::time::Duration;

use crate::api::WebState;

/// How often the server looks.
pub const EVERY: Duration = Duration::from_secs(5 * 60);

/// Looks every `every` until the process ends, the first time one `every`
/// after the start.
pub async fn close_idle_tabs(state: Arc<WebState>, every: Duration) {
    loop {
        tokio::time::sleep(every).await;
        let state = state.clone();
        // A look runs commands over SSH, which block; the next wait starts
        // once it is done.
        let _ = tokio::task::spawn_blocking(move || look(&state)).await;
    }
}

/// One look at every Herdr host: a host or folder that can't be reached is
/// skipped until the next one. Blocking.
pub fn look(state: &WebState) {
    for host in state.hosts.all() {
        if !host.config.herdr {
            continue;
        }
        let Ok(homes) = host.homes(false) else {
            continue;
        };
        for home in &homes {
            let keep = state.streams.shown(&host.config.id, home.kind);
            if let Ok(closed) = host.close_idle_tabs(home, &keep, false)
                && !closed.is_empty()
            {
                eprintln!(
                    "muxview-web: Closed {} idle tab(s) on {}",
                    closed.len(),
                    host.config.id
                );
            }
        }
    }
}
