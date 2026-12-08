//! The Kotlin server's `SetupTest`: which files Setup may open, and what its
//! pages are sent.

use indexmap::IndexMap;
use muxview_core::json::JsonVal;
use muxview_core::{
    AgentDocumentKind, AgentDocumentSummary, AgentHome, AgentKind, AgentProject, AgentSetupSummary,
};
use muxview_web::setup::{SetupPaths, SetupViews};

fn home(kind: AgentKind, path: &str) -> AgentHome {
    AgentHome {
        kind,
        path: path.to_string(),
        binary_installed: true,
    }
}

fn claude() -> AgentHome {
    home(AgentKind::Claude, "/home/dev/.claude")
}

fn codex() -> AgentHome {
    home(AgentKind::Codex, "/home/dev/.codex")
}

fn agy() -> AgentHome {
    home(AgentKind::Agy, "/home/dev/.gemini/antigravity-cli")
}

fn field<'a>(view: &'a JsonVal, key: &str) -> &'a JsonVal {
    view.get(key)
        .unwrap_or_else(|| panic!("no {key} in {view:?}"))
}

#[test]
fn only_the_agents_own_files_can_be_opened() {
    let claude = claude();
    assert!(SetupPaths::allowed(
        "/home/dev/.claude/settings.json",
        &claude
    ));
    assert!(SetupPaths::allowed(
        "/home/dev/.claude/skills/notes/SKILL.md",
        &claude
    ));
    // The Antigravity CLI reads Gemini's GEMINI.md, beside its own folder.
    assert!(SetupPaths::allowed("/home/dev/.gemini/GEMINI.md", &agy()));
    assert!(!SetupPaths::allowed(
        "/home/dev/.gemini/settings.json",
        &agy()
    ));
    assert!(!SetupPaths::allowed("/home/dev/.claude", &claude));
    assert!(!SetupPaths::allowed(
        "/home/dev/.claudex/settings.json",
        &claude
    ));
    assert!(!SetupPaths::allowed("/etc/passwd", &claude));
    assert!(!SetupPaths::allowed(
        "/home/dev/.claude/../.ssh/authorized_keys",
        &claude
    ));
    assert!(!SetupPaths::allowed(
        "/home/dev/.claude/./settings.json",
        &claude
    ));
    assert!(!SetupPaths::allowed(
        "/home/dev/.claude//settings.json",
        &claude
    ));
    assert!(!SetupPaths::allowed(
        "home/dev/.claude/settings.json",
        &claude
    ));
    assert!(!SetupPaths::allowed(
        "/home/dev/.claude/settings.json\u{0}.md",
        &claude
    ));
}

#[test]
#[ignore = "needs agent_session_index"]
fn a_document_is_below_its_kinds_folder() {
    let (claude, codex) = (claude(), codex());
    assert!(SetupPaths::document(
        "/home/dev/.claude/skills/notes",
        AgentDocumentKind::Skill,
        &claude
    ));
    assert!(SetupPaths::document(
        "/home/dev/.claude/agents/reviewer.md",
        AgentDocumentKind::Subagent,
        &claude
    ));
    assert!(SetupPaths::document(
        "/home/dev/.claude/projects/-home-dev-atlas/memory/tiles.md",
        AgentDocumentKind::Memory,
        &claude
    ));
    assert!(SetupPaths::document(
        "/home/dev/.codex/memories/tiles.md",
        AgentDocumentKind::Memory,
        &codex
    ));
    // Never the folder itself, nor another kind's.
    assert!(!SetupPaths::document(
        "/home/dev/.claude/skills",
        AgentDocumentKind::Skill,
        &claude
    ));
    assert!(!SetupPaths::document(
        "/home/dev/.claude/agents/reviewer.md",
        AgentDocumentKind::Skill,
        &claude
    ));
    assert!(!SetupPaths::document(
        "/home/dev/.claude/settings.json",
        AgentDocumentKind::Skill,
        &claude
    ));
    assert!(!SetupPaths::document(
        "/home/dev/.claude/skills/../settings.json",
        AgentDocumentKind::Skill,
        &claude
    ));
}

#[test]
fn paths_show_as_the_person_knows_them() {
    assert_eq!(
        "~/.claude/skills/notes/SKILL.md",
        SetupViews::shown("/home/dev/.claude/skills/notes/SKILL.md", &claude())
    );
    assert_eq!(
        "~/.gemini/antigravity-cli/settings.json",
        SetupViews::shown("/home/dev/.gemini/antigravity-cli/settings.json", &agy())
    );
    assert_eq!(
        "/home/dev/.gemini/GEMINI.md",
        SetupViews::shown("/home/dev/.gemini/GEMINI.md", &agy())
    );
}

fn pair(path: &str, shown: &str) -> (String, String) {
    (path.to_string(), shown.to_string())
}

#[test]
fn the_instructions_are_the_file_the_agent_reads() {
    let none = AgentSetupSummary::default();
    assert_eq!(
        pair("/home/dev/.claude/CLAUDE.md", "CLAUDE.md"),
        SetupViews::instructions(&claude(), Some(&none))
    );
    assert_eq!(
        pair("/home/dev/.gemini/GEMINI.md", "~/.gemini/GEMINI.md"),
        SetupViews::instructions(&agy(), Some(&none))
    );
}

#[test]
#[ignore = "needs agent_session_index"]
fn codex_reads_its_override_when_it_has_text() {
    assert_eq!(
        pair("/home/dev/.codex/AGENTS.md", "AGENTS.md"),
        SetupViews::instructions(&codex(), Some(&AgentSetupSummary::default()))
    );
    let summary = AgentSetupSummary {
        codex_override: true,
        ..AgentSetupSummary::default()
    };
    assert_eq!(
        pair("/home/dev/.codex/AGENTS.override.md", "AGENTS.override.md"),
        SetupViews::instructions(&codex(), Some(&summary))
    );
}

#[test]
#[ignore = "needs agent_settings"]
fn claude_codes_setup_shows_what_its_files_say() {
    let settings = r#"{"model": "sonnet", "permissions": {"defaultMode": "plan"}, "enabledPlugins": {"tools@acme": true}}"#;
    let installed = r#"{"version": 2, "plugins": {"tools@acme": [{"scope": "user"}], "search@acme": [{"scope": "user"}]}}"#;
    let mut counts = IndexMap::new();
    counts.insert(AgentDocumentKind::Skill, 2);
    let summary = AgentSetupSummary {
        counts,
        synced_skills: 1,
        settings: Some(settings.as_bytes().to_vec()),
        installed_plugins: Some(installed.as_bytes().to_vec()),
        ..AgentSetupSummary::default()
    };
    let view = SetupViews::setup(&claude(), "Lab", true, &summary, None);
    let claude_view = field(&view, "claude");
    assert_eq!(Some("sonnet"), field(claude_view, "model").as_str());
    assert_eq!(Some("plan"), field(claude_view, "mode").as_str());
    assert_eq!(Some(2.0), field(field(&view, "counts"), "skill").as_num());
    assert_eq!(Some(1.0), field(&view, "syncedSkills").as_num());
    assert_eq!(Some("~/.claude"), field(&view, "folderShown").as_str());
    let mut plugins: Vec<(String, bool)> = field(&view, "plugins")
        .arr()
        .iter()
        .map(|it| (field(it, "key").str(), field(it, "enabled").bool()))
        .collect();
    plugins.sort();
    assert_eq!(
        vec![
            ("search@acme".to_string(), false),
            ("tools@acme".to_string(), true)
        ],
        plugins
    );
    assert!(field(&view, "codex").is_null());
}

#[test]
#[ignore = "needs agent_settings"]
fn a_settings_file_that_cant_be_read_shows_as_one_that_sets_nothing() {
    let summary = AgentSetupSummary {
        settings: Some(b"{ not json".to_vec()),
        ..AgentSetupSummary::default()
    };
    let view = SetupViews::setup(&claude(), "Lab", false, &summary, None);
    let claude_view = field(&view, "claude");
    assert!(field(claude_view, "model").is_null());
    assert!(
        field(claude_view, "models")
            .arr()
            .iter()
            .any(|model| model.as_str() == Some("opus"))
    );
}

#[test]
#[ignore = "needs agent_setup_summary"]
fn codexs_values_come_with_the_ones_it_knows() {
    let config = "model = \"gpt-5.2-codex\"\napproval_policy = \"never\"\n";
    let summary = AgentSetupSummary {
        settings: Some(config.as_bytes().to_vec()),
        ..AgentSetupSummary::default()
    };
    let view = SetupViews::setup(&codex(), "Lab", true, &summary, None);
    let codex_view = field(&view, "codex");
    assert_eq!(Some("gpt-5.2-codex"), field(codex_view, "model").as_str());
    let approvals = field(codex_view, "approval_policy");
    assert_eq!(Some("never"), field(approvals, "value").as_str());
    assert_eq!(Some(true), field(approvals, "editable").as_bool());
    let known: Vec<String> = field(approvals, "known")
        .arr()
        .iter()
        .map(JsonVal::str)
        .collect();
    assert_eq!(vec!["on-request", "never"], known);
    let sandbox = field(codex_view, "sandbox_mode");
    assert!(field(sandbox, "value").is_null());
}

/// A memory group is named as its project is; a folder no known session
/// ran in, after its folder.
#[test]
#[ignore = "needs agent_session_index"]
fn memory_groups_are_named_as_their_projects() {
    let note = |group: &str| AgentDocumentSummary {
        kind: AgentDocumentKind::Memory,
        path: format!("/home/dev/.claude/projects/{group}/memory/a.md"),
        name: "a".to_string(),
        description: None,
        excerpt: None,
        read_only: false,
        group: Some(group.to_string()),
    };
    let items = vec![
        note("-home-dev-code-lantern"),
        note("-home-dev-code-lantern"),
        note("-home-dev-old-kite"),
    ];
    let projects = vec![AgentProject {
        key: "/home/dev/.claude/projects/-home-dev-code-lantern".to_string(),
        cwd: Some("/home/dev/code/lantern".to_string()),
        name: "lantern".to_string(),
        sessions: Vec::new(),
    }];
    let mut expected = IndexMap::new();
    expected.insert("-home-dev-code-lantern".to_string(), "lantern".to_string());
    expected.insert(
        "-home-dev-old-kite".to_string(),
        "home-dev-old-kite".to_string(),
    );
    assert_eq!(expected, SetupViews::project_names(&items, &projects));
}
