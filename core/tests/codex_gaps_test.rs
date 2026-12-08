// Port of agent/CodexGapsTest.kt in
// android/agent-core/src/test/kotlin/app/local1st/muxview, itself a port of
// `apple/Tests/MuxviewCoreTests/CodexGapsTests.swift`: what Claude Code
// showed and Codex did not: Codex's model list (start options, Setup, model
// names), what its slash commands print, its memories and plugins. Screens
// and files from the Codex CLI 0.169 lab on 2026-11-16 (a lab account; the
// address in `/status` replaced), the same fixtures as iOS.

use muxview_core::prelude::*;

fn fixture(name: &str) -> String {
    let path = format!("{}/tests/fixtures/codex/{name}", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(&path).unwrap_or_else(|error| panic!("{name}: {error}"));
    String::from_utf8_lossy(&bytes).into_owned()
}

fn catalog() -> CodexModelCatalog {
    CodexModelCatalog::parse(&fixture("models_cache.json")).expect("a catalog")
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| item.to_string()).collect()
}

// ---- Models ----

#[test]
fn model_list_as_codex_orders_it() {
    let catalog = catalog();
    assert_eq!(
        catalog
            .models
            .iter()
            .map(|m| m.slug.as_str())
            .collect::<Vec<_>>(),
        vec![
            "gpt-reserve",
            "gpt-6-luna",
            "gpt-5.6-terra",
            "gpt-5.6-luna",
            "codex-auto-review"
        ]
    );
    // `/model` lists the visible ones only.
    assert_eq!(
        catalog
            .listed()
            .iter()
            .map(|m| m.slug.clone())
            .collect::<Vec<_>>(),
        strings(&["gpt-6-luna", "gpt-5.6-terra", "gpt-5.6-luna"])
    );
    let terra = catalog.model("gpt-5.6-terra").expect("terra");
    assert_eq!(terra.display_name, "GPT-5.6-Terra");
    assert_eq!(
        terra.efforts,
        strings(&["low", "medium", "high", "xhigh", "max", "ultra"])
    );
    assert_eq!(terra.default_effort.as_deref(), Some("medium"));
    assert_eq!(
        terra.summary.as_deref(),
        Some("Older balanced model for straightforward work.")
    );
}

#[test]
fn efforts_follow_the_model() {
    let catalog = catalog();
    assert_eq!(
        catalog.efforts(Some("gpt-6-luna")),
        strings(&["low", "medium", "high", "xhigh", "max"])
    );
    // No model picked: whatever a listed model takes.
    assert_eq!(
        catalog.efforts(None),
        strings(&["low", "medium", "high", "xhigh", "max", "ultra"])
    );
    assert_eq!(
        AgentStartOptions::efforts_for(AgentKind::Codex, Some("gpt-5.6-terra"), Some(&catalog))
            .last()
            .map(String::as_str),
        Some("ultra")
    );
    assert_eq!(
        AgentStartOptions::efforts_for(AgentKind::Codex, None, None),
        AgentStartOptions::CODEX_EFFORTS.to_vec()
    );
    assert_eq!(
        AgentStartOptions::models(AgentKind::Codex, Some(&catalog)),
        strings(&["gpt-6-luna", "gpt-5.6-terra", "gpt-5.6-luna"])
    );
    assert_eq!(
        AgentStartOptions::models(AgentKind::Codex, None),
        Vec::<String>::new()
    );
}

#[test]
fn start_options_checked_against_the_list() {
    let catalog = catalog();
    let picked = AgentStartOptions {
        mode: Some(AgentStartOptions::CODEX_ASK.into()),
        effort: Some("ultra".into()),
        model: Some("gpt-5.6-terra".into()),
    };
    assert_eq!(picked.known(AgentKind::Codex, Some(&catalog)), picked);
    assert_eq!(
        picked.arguments(AgentKind::Codex, Some(&catalog)),
        strings(&[
            "--sandbox",
            "workspace-write",
            "--ask-for-approval",
            "on-request",
            "--model",
            "gpt-5.6-terra",
            "-c",
            "model_reasoning_effort=\"ultra\"",
        ])
    );
    // Luna has no Ultra: the effort falls away, the model stays.
    assert_eq!(
        AgentStartOptions {
            model: Some("gpt-6-luna".into()),
            ..picked.clone()
        }
        .known(AgentKind::Codex, Some(&catalog)),
        AgentStartOptions {
            mode: Some(AgentStartOptions::CODEX_ASK.into()),
            effort: None,
            model: Some("gpt-6-luna".into()),
        }
    );
    // A model Codex no longer lists is dropped.
    assert_eq!(
        AgentStartOptions {
            model: Some("gpt-4-old".into()),
            ..AgentStartOptions::default()
        }
        .known(AgentKind::Codex, Some(&catalog))
        .model,
        None
    );
    // Without the list nothing can be checked, so nothing is dropped.
    assert_eq!(picked.known(AgentKind::Codex, None), picked);
    assert_eq!(
        AgentStartOptions {
            effort: Some("ultra".into()),
            ..AgentStartOptions::default()
        }
        .known(AgentKind::Claude, None)
        .effort,
        None
    );
}

#[test]
fn model_names_as_codex_shows_them() {
    let catalog = catalog();
    assert_eq!(
        CodexModelCatalog::display_name("gpt-6-luna", Some(&catalog)),
        "GPT-6-Luna"
    );
    assert_eq!(
        CodexModelCatalog::display_name("GPT-6-LUNA", Some(&catalog)),
        "GPT-6-Luna"
    );
    // Not in the list (or no list yet): named the way Codex names them.
    assert_eq!(
        CodexModelCatalog::display_name("gpt-5.6-terra", None),
        "GPT-5.6-Terra"
    );
    assert_eq!(
        CodexModelCatalog::display_name("gpt-5-codex", None),
        "GPT-5-Codex"
    );
    assert_eq!(CodexModelCatalog::display_name("o3", None), "O3");
    assert_eq!(CodexModelCatalog::parse("{\"models\":[]}"), None);
    assert_eq!(CodexModelCatalog::parse("not json"), None);
}

#[test]
fn ultra_on_codex_screens() {
    assert_eq!(
        CodexScreens::effort_value("Ultra").as_deref(),
        Some("ultra")
    );
    let footer = CodexScreens::footer(
        "• done\n\n› Ask Codex to do anything\n\n  GPT-5.6-Terra ultra · ~/code/probe\n  ← for agents · ? for shortcuts",
    );
    assert_eq!(
        footer.as_ref().map(|f| f.model.as_str()),
        Some("GPT-5.6-Terra")
    );
    assert_eq!(
        footer.as_ref().and_then(|f| f.effort.as_deref()),
        Some("ultra")
    );
}

// ---- What a slash command printed ----

#[test]
fn which_texts_are_commands() {
    assert!(CodexCommandOutput::is_command("/status"));
    assert!(CodexCommandOutput::is_command(" /mcp verbose "));
    assert!(CodexCommandOutput::is_command("/debug-config"));
    assert!(!CodexCommandOutput::is_command("/new"));
    assert!(!CodexCommandOutput::is_command("/clear"));
    assert!(!CodexCommandOutput::is_command(
        "/Users/me/file.txt is broken"
    ));
    assert!(!CodexCommandOutput::is_command("/status\nand more"));
    assert!(!CodexCommandOutput::is_command("status"));
    assert!(!CodexCommandOutput::is_command("// comment"));
}

fn printed(before: &str, after: &str, command: &str) -> Option<String> {
    let old = CodexScreens::conversation(&fixture(before)).expect("the conversation before");
    let new = CodexScreens::conversation(&fixture(after)).expect("the conversation after");
    CodexCommandOutput::printed(&old, &new, command)
}

#[test]
fn ps_prints_its_block() {
    assert_eq!(
        printed("ps-before.txt", "ps-after.txt", "/ps").as_deref(),
        Some("Background terminals\n\n  • No background terminals running.")
    );
}

#[test]
fn ps_names_the_background_commands() {
    assert_eq!(
        CodexCommandOutput::background_commands(
            "Background terminals\n\n  • sleep 240\n  • sleep 300"
        ),
        Some(strings(&["sleep 240", "sleep 300"]))
    );
    assert_eq!(
        CodexCommandOutput::background_commands(
            "Background terminals\n\n  • No background terminals running."
        ),
        Some(vec![])
    );
    assert_eq!(
        CodexCommandOutput::background_commands("🔌  MCP Tools"),
        None
    );
}

/// The same block twice in a row: only the second is new.
#[test]
fn the_same_output_again_is_still_new() {
    assert_eq!(
        printed("ps-after.txt", "ps-again.txt", "/ps").as_deref(),
        Some("Background terminals\n\n  • No background terminals running.")
    );
}

/// `/pwd` prints a line without echoing the command.
#[test]
fn output_without_an_echo() {
    assert_eq!(
        printed("ps-again.txt", "pwd-after.txt", "/pwd").as_deref(),
        Some("• Current working directory: /Users/Shared/codexlab/code/probe")
    );
}

#[test]
fn status_keeps_its_columns() {
    let text = printed("status-before.txt", "status-after.txt", "/status").expect("output");
    let lines: Vec<&str> = text.split('\n').collect();
    assert_eq!(lines.first(), Some(&">_ OpenAI Codex (v0.169.0)"));
    assert!(
        lines.contains(&"Model:               GPT-6-Luna (reasoning medium)"),
        "{text}"
    );
    assert!(
        lines.contains(&"Permissions:         Workspace (Ask for approval)"),
        "{text}"
    );
    assert!(!text.contains("Ask Codex to do anything"));
}

#[test]
fn nothing_new_is_no_output() {
    assert_eq!(printed("ps-after.txt", "ps-after.txt", "/ps"), None);
}

#[test]
fn conversation_stops_at_the_box() {
    let lines = CodexScreens::conversation(&fixture("ps-after.txt")).expect("the conversation");
    assert_eq!(
        lines.last().map(String::as_str),
        Some("  • No background terminals running.")
    );
    // A full-screen view has no box.
    assert_eq!(CodexScreens::conversation(&fixture("diff-page1.txt")), None);
    assert!(!CodexScreens::is_working(&fixture("ps-after.txt")));
    assert!(CodexScreens::is_working(
        "› Run it\n\n• Working (3s • esc to interrupt)\n\n› Ask Codex to do anything\n\n  GPT-6-Luna default · ~"
    ));
}

// ---- Full-screen views ----

#[test]
fn diff_view_page_by_page() {
    let first = CodexCommandOutput::page(&fixture("diff-page1.txt")).expect("the first page");
    assert_eq!(first.title, "DIFF");
    assert_eq!(first.percent, 0);
    assert_eq!(
        first.lines.first().map(String::as_str),
        Some("diff --git a/a.txt b/a.txt")
    );
    let second = CodexCommandOutput::page(&fixture("diff-page2.txt")).expect("the second page");
    let end = CodexCommandOutput::page(&fixture("diff-end.txt")).expect("the last page");
    assert_eq!(end.percent, 100);
    assert_eq!(end.lines.last().map(String::as_str), Some("+120"));
    fn numbers(lines: &[String]) -> Vec<i32> {
        lines
            .iter()
            .filter(|line| line.starts_with('+'))
            .filter_map(|line| kt::to_int_or_null(&line[1..]))
            .collect()
    }
    // The second page was 34 ↓ down: it overlaps the first.
    let mut read = CodexCommandOutput::appending(&first.lines, &[]);
    read = CodexCommandOutput::appending(&second.lines, &read);
    assert_eq!(
        numbers(&read),
        (1..=56).collect::<Vec<_>>(),
        "each line once, in order"
    );
    // The fixture's end page was a jump past the lines between: no overlap, nothing doubled.
    read = CodexCommandOutput::appending(&end.lines, &read);
    assert_eq!(numbers(&read), (1..=56).chain(86..=120).collect::<Vec<_>>());
    assert_eq!(CodexCommandOutput::page(&fixture("ps-after.txt")), None);
}

#[test]
fn pages_line_up_on_their_overlap() {
    assert_eq!(
        CodexCommandOutput::appending(&strings(&["c", "d", "e"]), &strings(&["a", "b", "c"])),
        strings(&["a", "b", "c", "d", "e"])
    );
    assert_eq!(
        CodexCommandOutput::appending(&strings(&["x"]), &strings(&["a"])),
        strings(&["a", "x"])
    );
    assert_eq!(
        CodexCommandOutput::appending(&strings(&["b", "c"]), &strings(&["a", "b", "c"])),
        strings(&["a", "b", "c"])
    );
}

// ---- Setup: memories and plugins ----

#[test]
fn setup_reads_codex_memories_and_plugins() {
    let home = AgentHome {
        kind: AgentKind::Codex,
        path: "/home/dev/.codex".into(),
        binary_installed: true,
    };
    let command = AgentSetupSummary::command(&home);
    assert!(command.contains("/memories"));
    assert!(command.contains("/plugins/cache/*/*/*/.codex-plugin/plugin.json"));
    let manifest = r#"{"name":"visualize","version":"1.0.89","description":"Create interactive charts.","interface":{"displayName":"Visualize","shortDescription":"Create interactive visuals"}}"#;
    let older = r#"{"name":"visualize","version":"1.0.9","interface":{"displayName":"Visualize"}}"#;
    let pets =
        r#"{"name":"work-pets","version":"0.1.6","description":"Pets that keep you company."}"#;
    let root = "/home/dev/.codex/plugins/cache/openai-curated-remote";
    let output = [
        "xf-count skill 2".to_string(),
        "xf-count memory 4".to_string(),
        "xf-none settings".to_string(),
        format!("xf-plugin {root}/visualize/1.0.89/.codex-plugin/plugin.json"),
        manifest.to_string(),
        "xf-plugin-end".to_string(),
        format!("xf-plugin {root}/visualize/1.0.9/.codex-plugin/plugin.json"),
        older.to_string(),
        "xf-plugin-end".to_string(),
        format!("xf-plugin {root}/work-pets/0.1.6/.codex-plugin/plugin.json"),
        pets.to_string(),
        "xf-plugin-end".to_string(),
        format!("xf-plugin {root}/broken/1.0.0/.codex-plugin/plugin.json"),
        "{not json".to_string(),
        "xf-plugin-end".to_string(),
        "xf-done".to_string(),
    ]
    .join("\n");
    let summary = AgentSetupSummary::parse(&output).expect("a summary");
    assert_eq!(summary.count(AgentDocumentKind::Memory), 4);
    assert_eq!(
        summary
            .codex_plugins
            .iter()
            .map(|p| p.display_name.as_str())
            .collect::<Vec<_>>(),
        vec!["Visualize", "work-pets"]
    );
    let visualize = &summary.codex_plugins[0];
    assert_eq!(visualize.version.as_deref(), Some("1.0.89"));
    assert_eq!(
        visualize.summary.as_deref(),
        Some("Create interactive visuals")
    );
    assert_eq!(visualize.marketplace, "openai-curated-remote");
    assert_eq!(visualize.folder, format!("{root}/visualize/1.0.89"));
    assert_eq!(
        summary
            .codex_plugins
            .last()
            .and_then(|p| p.summary.as_deref()),
        Some("Pets that keep you company.")
    );
}

#[test]
fn codex_memories_as_documents() {
    let home = AgentHome {
        kind: AgentKind::Codex,
        path: "/home/dev/.codex".into(),
        binary_installed: true,
    };
    assert!(AgentDocumentKind::Memory.available(AgentKind::Codex));
    assert_eq!(
        AgentDocumentKind::Memory.folder(AgentKind::Codex),
        "memories"
    );
    assert_eq!(
        AgentDocumentKind::Memory.folder(AgentKind::Claude),
        "projects"
    );
    assert!(
        AgentDocuments::list_command(AgentDocumentKind::Memory, &home)
            .contains("/home/dev/.codex/memories")
    );
    let root = "/home/dev/.codex/memories";
    let output = [
        format!("xf-doc {root}/MEMORY.md"),
        "xf-body".to_string(),
        "# Handbook".to_string(),
        String::new(),
        "xf-end".to_string(),
        format!("xf-doc {root}/memory_summary.md"),
        "xf-body".to_string(),
        "v1".to_string(),
        String::new(),
        "xf-end".to_string(),
        format!("xf-doc {root}/rollout_summaries/2026-11-15-hello.md"),
        "xf-body".to_string(),
        "Added hello.sh".to_string(),
        String::new(),
        "xf-end".to_string(),
        "xf-done".to_string(),
    ]
    .join("\n");
    let items =
        AgentDocuments::parse_list(&output, AgentDocumentKind::Memory, &home).expect("a list");
    // Codex's MEMORY.md is a memory, unlike Claude Code's index.
    assert_eq!(
        items.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(),
        vec!["MEMORY", "memory_summary", "2026-11-15-hello"]
    );
    assert_eq!(
        items.iter().map(|i| i.group.as_deref()).collect::<Vec<_>>(),
        vec![None, None, Some("rollout_summaries")]
    );
    assert_eq!(items[0].excerpt.as_deref(), Some("Handbook"));
}
