// Port of AgentSetupTest.kt in android/agent-core/src/test/kotlin/app/local1st/muxview/agent,
// itself a port of `AgentSetupTests` in `apple/Tests/MuxviewCoreTests/AgentDocumentTests.swift`.

use muxview_core::prelude::*;

fn text(data: &[u8]) -> String {
    String::from_utf8(data.to_vec()).expect("the writer writes UTF-8")
}

fn plugins(list: &[(&str, bool)]) -> IndexMap<String, bool> {
    list.iter()
        .map(|(key, on)| (key.to_string(), *on))
        .collect()
}

fn home(kind: AgentKind, path: &str) -> AgentHome {
    AgentHome {
        kind,
        path: path.to_string(),
        binary_installed: true,
    }
}

#[test]
fn the_summary_counts_and_carries_the_files() {
    let output = r#"xf-count skill 2
xf-count synced 13
xf-count subagent    1
xf-count command 0
xf-count rule 0
xf-count memory 27
xf-file settings
{
  "model": "sonnet",
  "permissions": {"defaultMode": "acceptEdits"}
}
xf-file-end
xf-none plugins
xf-done"#;
    let summary = AgentSetupSummary::parse(output);
    assert_eq!(
        Some(2),
        summary.as_ref().map(|s| s.count(AgentDocumentKind::Skill))
    );
    assert_eq!(Some(13), summary.as_ref().map(|s| s.synced_skills));
    assert_eq!(
        Some(1),
        summary
            .as_ref()
            .map(|s| s.count(AgentDocumentKind::Subagent)),
        "BSD wc pads its number"
    );
    assert_eq!(
        Some(27),
        summary.as_ref().map(|s| s.count(AgentDocumentKind::Memory))
    );
    assert_eq!(
        None,
        summary.as_ref().and_then(|s| s.installed_plugins.clone())
    );
    let settings = AgentClaudeSettings::from_settings(
        &summary
            .as_ref()
            .and_then(|s| s.settings.clone())
            .unwrap_or_default(),
    )
    .unwrap();
    assert_eq!(Some("sonnet"), settings.model.as_deref());
    assert_eq!(Some("acceptEdits"), settings.permission_mode.as_deref());
    assert_eq!(None, AgentSetupSummary::parse("xf-count skill 2\n"));

    let claude = AgentSetupSummary::command(&home(AgentKind::Claude, "/home/dev/.claude"));
    assert!(claude.contains("installed_plugins.json") && claude.contains("settings.json"));
    let codex = AgentSetupSummary::command(&home(AgentKind::Codex, "/home/dev/.codex"));
    assert!(codex.contains("config.toml") && !codex.contains("installed_plugins"));
    // The Swift test prints these; here they are checked against what it prints.
    assert_eq!(CLAUDE_COMMAND, claude);
    assert_eq!(CODEX_COMMAND, codex);
}

#[test]
fn the_model_picker_keeps_the_rest_of_settings() {
    let file = br#"{"model": "default", "theme": "dark", "temperature": 0.1, "enabledPlugins": {"a@m": true}}"#;
    let settings = AgentClaudeSettings::from_settings(file).unwrap();
    assert_eq!(
        None,
        settings.selected_model(),
        "default is the same as not set"
    );
    assert_eq!(
        vec![
            None,
            Some("opus".to_string()),
            Some("sonnet".to_string()),
            Some("haiku".to_string()),
            Some("fable".to_string()),
            Some("opusplan".to_string()),
        ],
        settings.offered_models()
    );
    assert_eq!(plugins(&[("a@m", true)]), settings.enabled_plugins);

    let opus = AgentClaudeSettings::applying(Some("opus"), file).unwrap();
    let text = text(&opus);
    assert!(text.contains("\"model\": \"opus\""), "{text}");
    assert!(text.contains("\"temperature\": 0.1,"), "{text}");
    assert!(text.contains("\"theme\": \"dark\""), "{text}");
    let cleared = AgentClaudeSettings::applying(None, &opus).unwrap();
    assert_eq!(
        None,
        AgentClaudeSettings::from_settings(&cleared).unwrap().model
    );

    let custom = AgentClaudeSettings::from_settings(br#"{"model": "claude-opus-5-5"}"#).unwrap();
    assert_eq!(
        Some(&Some("claude-opus-5-5".to_string())),
        custom.offered_models().last()
    );

    let off = AgentClaudeSettings::applying_plugin("a@m", false, file).unwrap();
    assert_eq!(
        plugins(&[("a@m", false)]),
        AgentClaudeSettings::from_settings(&off)
            .unwrap()
            .enabled_plugins
    );
    let added = AgentClaudeSettings::applying_plugin("b@m", true, &[]).unwrap();
    assert_eq!(
        plugins(&[("b@m", true)]),
        AgentClaudeSettings::from_settings(&added)
            .unwrap()
            .enabled_plugins
    );
}

#[test]
fn installed_plugins_are_read_from_their_record() {
    let record = br#"{"version": 2, "plugins": {"cloudflare@claude-plugins-official": [{"scope": "user"}], "a@local": []}}"#;
    assert_eq!(
        vec!["a@local", "cloudflare@claude-plugins-official"],
        AgentPlugins::installed(record)
    );
    assert_eq!(
        "cloudflare",
        AgentPlugins::split("cloudflare@claude-plugins-official").0
    );
    assert_eq!(
        Some("claude-plugins-official".to_string()),
        AgentPlugins::split("cloudflare@claude-plugins-official").1
    );
    assert_eq!(None, AgentPlugins::split("plain").1);
    assert_eq!(Vec::<String>::new(), AgentPlugins::installed(b"not json"));
}

#[test]
fn codex_config_edits_only_top_level_keys() {
    let config = r#"# My Codex setup
model = "gpt-5.2-codex"
approval_policy = 'on-request' # ask first

[profiles.fast]
model = "gpt-5.2-mini"

[mcp_servers.docs]
command = "npx""#;
    assert_eq!(
        Some("gpt-5.2-codex".to_string()),
        CodexConfigToml::value("model", config)
    );
    assert_eq!(
        Some("on-request".to_string()),
        CodexConfigToml::value("approval_policy", config)
    );
    assert_eq!(None, CodexConfigToml::value("sandbox_mode", config));
    assert_eq!(
        None,
        CodexConfigToml::value("command", config),
        "Keys inside a table are not top level"
    );

    let sandbox = CodexConfigToml::setting("sandbox_mode", Some("workspace-write"), config);
    assert!(
        sandbox.contains("approval_policy = 'on-request' # ask first\nsandbox_mode = \"workspace-write\"\n\n[profiles.fast]\nmodel = \"gpt-5.2-mini\""),
        "{sandbox}"
    );
    let model = CodexConfigToml::setting("model", Some("gpt-5.2"), &sandbox);
    assert!(model.contains("model = \"gpt-5.2\"\n"));
    assert!(
        model.contains("[profiles.fast]\nmodel = \"gpt-5.2-mini\""),
        "A profile's model is left alone"
    );
    let cleared = CodexConfigToml::setting("approval_policy", None, &model);
    assert!(!cleared.contains("approval_policy"));
    assert!(cleared.contains("# My Codex setup\n"));

    assert_eq!(
        "model = \"gpt-5.2\"\n",
        CodexConfigToml::setting("model", Some("gpt-5.2"), "")
    );
    assert_eq!(
        "model = \"a\\\"b\"\n[tui]\nnotifications = true\n",
        CodexConfigToml::setting("model", Some("a\"b"), "[tui]\nnotifications = true\n")
    );
    assert_eq!(
        None,
        CodexConfigToml::value("model", "model_provider = \"x\"\n"),
        "model_provider is not model"
    );
    assert_eq!(
        Some("x".to_string()),
        CodexConfigToml::value("model_provider", "model_provider = \"x\"\n")
    );
}

#[test]
fn codex_settings_set_another_way_are_left_to_the_file() {
    assert!(
        CodexConfigToml::editable("approval_policy", "model = \"x\"\n"),
        "missing: the form may add it"
    );
    assert!(CodexConfigToml::editable(
        "approval_policy",
        "approval_policy = \"never\"\n"
    ));
    assert!(!CodexConfigToml::editable(
        "approval_policy",
        "approval_policy = { granular = { rules = true } }\n"
    ));
    assert!(!CodexConfigToml::editable(
        "approval_policy",
        "model = \"x\"\n\n[approval_policy.granular]\nrules = true\n"
    ));
    assert!(
        !CodexConfigToml::editable("sandbox_mode", "default_permissions = \":workspace\"\n"),
        "default_permissions wins"
    );
    assert!(CodexConfigToml::editable(
        "sandbox_mode",
        "[sandbox_workspace_write]\nnetwork_access = true\n"
    ));
    assert_eq!(
        &["on-request", "never"],
        CodexConfigToml::APPROVAL_POLICIES,
        "untrusted stops Codex from loading"
    );

    let summary =
        AgentSetupSummary::parse("xf-count skill 1\nxf-override\nxf-none settings\nxf-done\n");
    assert_eq!(Some(true), summary.map(|s| s.codex_override));
}

// Kotlin only. Every expectation below is what the Swift original gives for the same input.

const PERMISSION_SETTINGS: &str = r#"{
  "model": "opus",
  "permissions": {
    "defaultMode": "default",
    "allow": ["Bash(swift test:*)", "Bash(git log:*)"],
    "deny": ["Read(./.env)"],
    "additionalDirectories": ["../shared"]
  },
  "hooks": {"SessionStart": [{"hooks": [{"type": "command", "command": "bash '/home/dev/.claude/hooks/herdr-agent-state.sh' session"}]}]}
}"#;

#[test]
fn settings_are_written_by_the_same_writer_as_permissions() {
    let permission_settings = PERMISSION_SETTINGS.as_bytes();
    let expected = r#"{
  "hooks": {
    "SessionStart": [
      {
        "hooks": [
          {
            "command": "bash '/home/dev/.claude/hooks/herdr-agent-state.sh' session",
            "type": "command"
          }
        ]
      }
    ]
  },
  "model": "sonnet",
  "permissions": {
    "additionalDirectories": [
      "../shared"
    ],
    "allow": [
      "Bash(swift test:*)",
      "Bash(git log:*)"
    ],
    "defaultMode": "default",
    "deny": [
      "Read(./.env)"
    ]
  }
}
"#;
    assert_eq!(
        expected,
        text(&AgentClaudeSettings::applying(Some("sonnet"), permission_settings).unwrap())
    );
    let plugin = text(
        &AgentClaudeSettings::applying_plugin(
            "cloudflare@claude-plugins-official",
            true,
            permission_settings,
        )
        .unwrap(),
    );
    assert!(
        plugin.starts_with("{\n  \"enabledPlugins\": {\n    \"cloudflare@claude-plugins-official\": true\n  },\n  \"hooks\": {\n"),
        "{plugin}"
    );
    let saved = AgentPermissions::from_settings(permission_settings)
        .unwrap()
        .applying(permission_settings)
        .unwrap();
    assert_eq!(
        text(&saved),
        text(&AgentClaudeSettings::applying(Some("opus"), &saved).unwrap()),
        "Either form saving the file gives the same text"
    );
}

#[test]
fn a_plugin_switch_reads_one_and_zero_as_foundation_does() {
    let settings = AgentClaudeSettings::from_settings(
        br#"{"enabledPlugins": {"one": 1, "zero": 0, "two": 2, "s": "true", "t": true}}"#,
    )
    .unwrap();
    assert_eq!(
        plugins(&[("one", true), ("zero", false), ("t", true)]),
        settings.enabled_plugins
    );
    assert_eq!(
        AgentClaudeSettings::default(),
        AgentClaudeSettings::from_settings(b" \n").unwrap()
    );
    assert!(
        AgentClaudeSettings::from_settings(b"[1]")
            .unwrap_err()
            .is_io()
    );
    assert!(
        AgentClaudeSettings::applying(Some("opus"), b"{ not json")
            .unwrap_err()
            .is_io()
    );
    assert_eq!(
        "{\n  \"enabledPlugins\": {\n    \"a\": true\n  }\n}\n",
        text(
            &AgentClaudeSettings::applying_plugin("a", true, br#"{"enabledPlugins": [1]}"#)
                .unwrap()
        )
    );
}

#[test]
fn plugins_sort_and_split_as_on_ios() {
    let record =
        br#"{"plugins": {"z@m": [], "a@local": [], "A@b": [], "item10@x": [], "item2@x": []}}"#;
    assert_eq!(
        vec!["A@b", "a@local", "item2@x", "item10@x", "z@m"],
        AgentPlugins::installed(record)
    );
    assert_eq!(("@lead".to_string(), None), AgentPlugins::split("@lead"));
    assert_eq!(
        ("a@b".to_string(), Some("c".to_string())),
        AgentPlugins::split("a@b@c")
    );
    assert_eq!(
        ("a".to_string(), Some(String::new())),
        AgentPlugins::split("a@")
    );
}

#[test]
fn codex_keys_are_matched_as_swift_matches_them() {
    assert_eq!(
        Some("tight".to_string()),
        CodexConfigToml::value("model", "model=\"tight\"")
    );
    assert_eq!(
        Some("tabs".to_string()),
        CodexConfigToml::value("model", "model\t =\t 'tabs' # c\n")
    );
    assert_eq!(
        None,
        CodexConfigToml::value("model", "model =\u{338} 'x'\n"),
        "Not a key line: the = has a mark on it"
    );
    assert_eq!(
        None,
        CodexConfigToml::value("model", "model = \"bad \\x41\"\n")
    );
    assert_eq!(
        Some("é\u{1F600}".to_string()),
        CodexConfigToml::value("model", "model = \"\\u00e9\\U0001F600\"\n")
    );
    assert_eq!(
        "model = \"x\"\r\n[t]\r\n",
        CodexConfigToml::setting("model", Some("x"), "[t]\r\n")
    );
    assert_eq!(
        "model = \"\\u0001\"\n",
        CodexConfigToml::setting("model", Some("\u{1}"), "\n")
    );
}

#[test]
fn summary_edges_match_ios() {
    let summary = AgentSetupSummary::parse(
        "xf-count skill +3\nxf-count rule 1 2\nxf-count memory x\nxf-count bogus 4\nxf-count  skill  5  \nxf-done",
    );
    assert_eq!(
        Some(IndexMap::from([(AgentDocumentKind::Skill, 5)])),
        summary.map(|s| s.counts)
    );
    // The file comes back as written, its own last line break included.
    assert_eq!(
        Some("{\"a\":1}\n".to_string()),
        AgentSetupSummary::parse("xf-file settings\n{\"a\":1}\n\nxf-file-end\nxf-done\n")
            .and_then(|s| s.settings)
            .map(|data| text(&data))
    );
    assert_eq!(
        Some(AgentSetupSummary::default()),
        AgentSetupSummary::parse("xf-done")
    );
    assert_eq!(
        Some(AgentSetupSummary {
            settings: Some(b"x".to_vec()),
            ..AgentSetupSummary::default()
        }),
        AgentSetupSummary::parse("xf-file settings\nx\nxf-file-end\nxf-done")
    );
}

const CLAUDE_COMMAND: &str = r#"exec /bin/sh -c 'r='\''/home/dev/.claude'\''; c() { n=0; for f in "$@"; do [ -f "$f" ] && n=$((n+1)); done; echo $n; }; echo "xf-count skill $(c "$r"/skills/*/SKILL.md)"; echo "xf-count synced $(c "$r"/skills/synced/*/*/SKILL.md)"; echo "xf-count subagent $(find "$r"/agents -type f -name '\''*.md'\'' 2>/dev/null | wc -l)"; echo "xf-count command $(find "$r"/commands -type f -name '\''*.md'\'' 2>/dev/null | wc -l)"; echo "xf-count rule $(find "$r"/rules -type f -name '\''*.md'\'' 2>/dev/null | wc -l)"; m=0; for f in "$r"/projects/*/memory/*.md; do [ -f "$f" ] || continue; case "$f" in */MEMORY.md) ;; *) m=$((m+1)) ;; esac; done; echo "xf-count memory $m"; if [ -f "$r"/settings.json ]; then echo "xf-file settings"; head -c 262144 "$r"/settings.json; echo; echo xf-file-end; else echo "xf-none settings"; fi; if [ -f "$r"/plugins/installed_plugins.json ]; then echo "xf-file plugins"; head -c 262144 "$r"/plugins/installed_plugins.json; echo; echo xf-file-end; else echo "xf-none plugins"; fi; echo xf-done'"#;

const CODEX_COMMAND: &str = r#"exec /bin/sh -c 'r='\''/home/dev/.codex'\''; c() { n=0; for f in "$@"; do [ -f "$f" ] && n=$((n+1)); done; echo $n; }; echo "xf-count skill $(c "$r"/skills/*/SKILL.md)"; [ -s "$r"/AGENTS.override.md ] && echo xf-override; echo "xf-count memory $(find "$r"/memories -type f -name '\''*.md'\'' 2>/dev/null | wc -l)"; if [ -f "$r"/config.toml ]; then echo "xf-file settings"; head -c 262144 "$r"/config.toml; echo; echo xf-file-end; else echo "xf-none settings"; fi; for f in "$r"/plugins/cache/*/*/*/.codex-plugin/plugin.json; do [ -f "$f" ] || continue; echo "xf-plugin $f"; head -c 32768 "$f"; echo; echo xf-plugin-end; done; echo xf-done'"#;
