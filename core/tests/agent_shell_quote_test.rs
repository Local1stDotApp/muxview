// Port of AgentShellQuoteTest.kt in android/agent-core/src/test/kotlin/app/local1st/muxview/agent,
// itself a port of `apple/Tests/MuxviewCoreTests/AgentShellQuoteTests.swift`: bugs found by
// checking the two ports against each other.

use muxview_core::*;

fn home() -> AgentHome {
    AgentHome {
        kind: AgentKind::Claude,
        path: "/home/dev/.claude".to_string(),
        binary_installed: true,
    }
}

#[test]
fn a_quote_holds_an_apostrophe_with_a_combining_mark() {
    assert_eq!(
        "'a'\\''\u{301}; echo PWNED; '\\'''",
        AgentShell::quote("a'\u{301}; echo PWNED; '")
    );
}

#[test]
fn crlf_files_list_like_any_other() {
    let output = "xf-doc /home/dev/.claude/skills/win/SKILL.md\nname: win\r\ndescription: Windows file\r\nxf-body\nBody\r\n\nxf-end\nxf-done\n";
    let items = AgentDocuments::parse_list(output, AgentDocumentKind::Skill, &home());
    let first = items.as_ref().and_then(|items| items.first());
    assert_eq!(Some("win"), first.map(|item| item.name.as_str()));
    assert_eq!(
        Some("Windows file"),
        first.and_then(|item| item.description.as_deref())
    );
    assert_eq!(Some("Body"), first.and_then(|item| item.excerpt.as_deref()));
    assert_eq!(
        "---\nname: x\ndescription: d\n---\n\nBody\r\n",
        AgentDocuments::new_text(AgentDocumentKind::Skill, "x", "d", "Body\r\n")
    );
}

#[test]
fn the_summary_keeps_the_file_as_written() {
    let with_newline =
        AgentSetupSummary::parse("xf-file settings\n{\"a\": 1}\n\nxf-file-end\nxf-done\n");
    assert_eq!(
        Some("{\"a\": 1}\n".to_string()),
        with_newline
            .and_then(|summary| summary.settings)
            .map(|data| String::from_utf8(data).unwrap())
    );
    let without = AgentSetupSummary::parse("xf-file settings\n{\"a\": 1}\nxf-file-end\nxf-done\n");
    assert_eq!(
        Some("{\"a\": 1}".to_string()),
        without
            .and_then(|summary| summary.settings)
            .map(|data| String::from_utf8(data).unwrap())
    );
    assert_eq!(
        Some(3),
        AgentSetupSummary::parse("xf-count skill 3\r\nxf-done\r\n")
            .map(|summary| summary.count(AgentDocumentKind::Skill))
    );
}

#[test]
fn a_new_key_in_a_crlf_config_goes_after_the_last_key() {
    let config = "model = \"x\"\r\n\r\n[tui]\r\nnotifications = true\r\n";
    assert_eq!(
        "model = \"x\"\r\napproval_policy = \"never\"\r\n\r\n[tui]\r\nnotifications = true\r\n",
        CodexConfigToml::setting("approval_policy", Some("never"), config)
    );
}
