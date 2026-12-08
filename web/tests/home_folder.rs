//! Port of HomeFolderTest.kt: the login's home folder, where the agent's
//! folder sits.

use muxview_core::{AgentHome, AgentKind};
use muxview_web::views::home_folder;

fn home(kind: AgentKind, path: &str) -> AgentHome {
    AgentHome {
        kind,
        path: path.into(),
        binary_installed: true,
    }
}

#[test]
fn the_home_folder_holds_the_agents_folder() {
    assert_eq!(
        "/home/dev",
        home_folder(&home(AgentKind::Claude, "/home/dev/.claude"))
    );
    assert_eq!(
        "/home/dev",
        home_folder(&home(AgentKind::Codex, "/home/dev/.codex"))
    );
    // Two folders down: the folder above it is ~/.gemini, not home.
    assert_eq!(
        "/home/dev",
        home_folder(&home(AgentKind::Agy, "/home/dev/.gemini/antigravity-cli"))
    );
    assert_eq!("/", home_folder(&home(AgentKind::Claude, "/.claude")));
}

#[test]
fn a_folder_elsewhere_gives_the_one_above_it() {
    assert_eq!(
        "/srv/agents",
        home_folder(&home(AgentKind::Claude, "/srv/agents/claude-home"))
    );
}
