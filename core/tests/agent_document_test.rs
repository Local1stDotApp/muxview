// Port of AgentDocumentTest.kt in android/agent-core/src/test/kotlin/app/local1st/muxview/agent,
// itself a port of `AgentDocumentTests` in `apple/Tests/MuxviewCoreTests/AgentDocumentTests.swift`.

use muxview_core::*;

const SKILL: &str = "---
name: release-notes
description: Draft release notes from the commits since the last tag.
allowed-tools: Bash(git log:*)
metadata:
  owner: dev
  tags: [notes, git]
---

# Release notes

List user-visible changes only.";

fn owned(list: &[&str]) -> Vec<String> {
    list.iter().map(|line| line.to_string()).collect()
}

fn some(text: &str) -> Option<String> {
    Some(text.to_string())
}

#[test]
fn reads_the_keys_a_form_shows_and_keeps_the_rest() {
    let document = AgentFrontmatterDocument::from_text(SKILL);
    assert_eq!(some("release-notes"), document.value("name"));
    assert_eq!(
        some("Draft release notes from the commits since the last tag."),
        document.value("description")
    );
    assert_eq!(some("Bash(git log:*)"), document.value("allowed-tools"));
    assert_eq!(
        None,
        document.value("metadata"),
        "A map is not a single value"
    );
    assert_eq!(None, document.value("license"));
    assert_eq!("\n", document.gap);
    assert_eq!(
        "# Release notes\n\nList user-visible changes only.", document.body,
        "The form starts at the text"
    );
    assert_eq!(
        SKILL,
        document.text(),
        "Reading and writing back changes nothing"
    );
}

#[test]
fn the_blank_lines_after_the_front_matter_are_kept_out_of_the_form() {
    let mut crlf = AgentFrontmatterDocument::from_text("---\r\nname: x\r\n---\r\n\r\nBody\r\n");
    assert_eq!("\r\n", crlf.gap);
    assert_eq!("Body\r\n", crlf.body);
    crlf.body = "New\r\n".to_string();
    assert_eq!("---\r\nname: x\r\n---\r\n\r\nNew\r\n", crlf.text());

    let blank = AgentFrontmatterDocument::from_text("---\nname: x\n---\n\n");
    assert_eq!("\n", blank.gap);
    assert_eq!("", blank.body);
    assert_eq!("---\nname: x\n---\n\n", blank.text());

    let indented = AgentFrontmatterDocument::from_text("---\nname: x\n---\n \t\n    code\n");
    assert_eq!(" \t\n", indented.gap);
    assert_eq!("    code\n", indented.body, "A line's own indent stays");

    let plain = AgentFrontmatterDocument::from_text("\n\nA note.\n");
    assert_eq!(None, plain.header);
    assert_eq!("\n\n", plain.gap);
    assert_eq!("A note.\n", plain.body);
    assert_eq!("\n\nA note.\n", plain.text());

    assert_eq!(
        "---\nname: x\ndescription: d\n---\n",
        AgentDocuments::new_text(AgentDocumentKind::Skill, "x", "d", "")
    );
}

#[test]
fn editing_the_description_touches_only_its_line() {
    let mut document = AgentFrontmatterDocument::from_text(SKILL);
    document.set("description", Some("Use when: the user asks for notes"));
    document.body = "New text.\n".to_string();
    let text = document.text();
    assert!(
        text.contains("description: \"Use when: the user asks for notes\"\n"),
        "{text}"
    );
    assert!(
        text.contains("allowed-tools: Bash(git log:*)\nmetadata:\n  owner: dev\n  tags: [notes, git]\n---\n\nNew text.\n"),
        "{text}"
    );
    assert_eq!(
        some("Use when: the user asks for notes"),
        AgentFrontmatterDocument::from_text(&text).value("description")
    );
}

#[test]
fn multi_line_values_are_read_and_replaced_whole() {
    let text = "---
name: pdf
description: >
  Use this skill whenever the user
  wants to do anything with PDFs.

  Not for images.
license: MIT
---
Body";
    let mut document = AgentFrontmatterDocument::from_text(text);
    assert_eq!(
        some("Use this skill whenever the user wants to do anything with PDFs.\nNot for images."),
        document.value("description")
    );
    assert_eq!(some("MIT"), document.value("license"));
    document.set("description", Some("Short"));
    assert_eq!(
        Some(owned(&["name: pdf", "description: Short", "license: MIT"])),
        document.header
    );

    let literal =
        AgentFrontmatterDocument::from_text("---\ndescription: |\n  one\n  two\nname: x\n---\n");
    assert_eq!(some("one\ntwo"), literal.value("description"));
    let plain_wrapped = AgentFrontmatterDocument::from_text(
        "---\ndescription: Use this skill\n  when asked\n---\n",
    );
    assert_eq!(
        some("Use this skill when asked"),
        plain_wrapped.value("description")
    );
    let quoted = AgentFrontmatterDocument::from_text(
        "---\nname: 'it''s'\ndescription: \"tab\\there \\\"q\\\" \\u00e9\"\n---\n",
    );
    assert_eq!(some("it's"), quoted.value("name"));
    assert_eq!(some("tab\there \"q\" é"), quoted.value("description"));
    let list = AgentFrontmatterDocument::from_text("---\ntools:\n  - Read\n  - Grep\n---\n");
    assert_eq!(None, list.value("tools"));
}

#[test]
fn values_are_quoted_only_when_yaml_needs_it() {
    assert_eq!(
        "release-notes",
        AgentFrontmatterDocument::encode("release-notes")
    );
    assert_eq!(
        "Draft notes, then stop.",
        AgentFrontmatterDocument::encode("Draft notes, then stop.")
    );
    assert_eq!(
        "\"Use when: asked\"",
        AgentFrontmatterDocument::encode("Use when: asked")
    );
    assert_eq!(
        "\"- starts like a list\"",
        AgentFrontmatterDocument::encode("- starts like a list")
    );
    assert_eq!("\"yes\"", AgentFrontmatterDocument::encode("yes"));
    assert_eq!("\"42\"", AgentFrontmatterDocument::encode("42"));
    assert_eq!(
        "\"two\\nlines \\\"q\\\"\"",
        AgentFrontmatterDocument::encode("two\nlines \"q\"")
    );
    assert_eq!("\"\"", AgentFrontmatterDocument::encode(""));
    assert_eq!("修复登录", AgentFrontmatterDocument::encode("修复登录"));
}

#[test]
fn a_file_without_front_matter_gets_one_when_a_key_is_set() {
    let mut document = AgentFrontmatterDocument::from_text("Just text\n");
    assert_eq!(None, document.header);
    assert_eq!(None, document.value("name"));
    document.set("description", Some("Added"));
    document.set("name", Some("first"));
    assert_eq!(
        "---\nname: first\ndescription: Added\n---\nJust text\n",
        document.text()
    );
    // An unclosed fence is text, not front matter.
    assert_eq!(
        None,
        AgentFrontmatterDocument::from_text("---\nname: x\nno closing fence").header
    );
}

#[test]
fn crlf_files_stay_crlf() {
    let mut document = AgentFrontmatterDocument::from_text("---\r\nname: x\r\n---\r\nBody\r\n");
    assert_eq!(some("x"), document.value("name"));
    document.set("description", Some("d"));
    assert_eq!(
        "---\r\nname: x\r\ndescription: d\r\n---\r\nBody\r\n",
        document.text()
    );
}

#[test]
fn removing_a_key_drops_its_continuation_lines() {
    let mut document = AgentFrontmatterDocument::from_text(
        "---\nname: x\ndescription: >\n  long\n  text\nmodel: opus\n---\n",
    );
    document.set("description", None);
    assert_eq!(Some(owned(&["name: x", "model: opus"])), document.header);
}

// Lists

fn home() -> AgentHome {
    AgentHome {
        kind: AgentKind::Claude,
        path: "/home/dev/.claude".to_string(),
        binary_installed: true,
    }
}

#[test]
fn lists_skills_with_synced_ones_last_and_read_only() {
    let output = "xf-doc /home/dev/.claude/skills/synced/acct_user/pdf/SKILL.md
name: pdf
description: Use this skill whenever the user wants to do anything with PDF files.
xf-body
# PDF Processing Guide

xf-end
xf-doc /home/dev/.claude/skills/release-notes/SKILL.md
name: release-notes
description: Draft release notes from commits
xf-body
List user-visible changes only.

xf-end
xf-doc /home/dev/.claude/skills/untitled/SKILL.md
xf-body
# Checklist
Run the tests.

xf-end
xf-done";
    let items = AgentDocuments::parse_list(output, AgentDocumentKind::Skill, &home());
    assert_eq!(
        Some(owned(&["release-notes", "untitled", "pdf"])),
        items
            .as_ref()
            .map(|items| items.iter().map(|item| item.name.clone()).collect())
    );
    assert_eq!(
        Some(vec![false, false, true]),
        items
            .as_ref()
            .map(|items| items.iter().map(|item| item.read_only).collect())
    );
    let items = items.unwrap();
    assert_eq!(
        some("Draft release notes from commits"),
        items[0].description
    );
    assert_eq!(
        some("Checklist"),
        items[1].excerpt,
        "A heading is shown without its marks"
    );
    assert_eq!(
        "/home/dev/.claude/skills/release-notes",
        items[0].item_path()
    );
    assert_eq!(
        None,
        AgentDocuments::parse_list(
            "xf-doc /x/SKILL.md\nname: a\n",
            AgentDocumentKind::Skill,
            &home()
        ),
        "Cut off output is not an empty list"
    );
}

#[test]
fn lists_memory_notes_by_project_without_the_index() {
    let output = "xf-doc /home/dev/.claude/projects/-home-dev-code-atlas/memory/MEMORY.md
xf-body
- [Tile cache](tile-cache.md)
xf-end
xf-doc /home/dev/.claude/projects/-home-dev-code-atlas/memory/tile-cache.md
type: project
xf-body
The tile cache is capped at 200 MB.
xf-end
xf-done";
    let items = AgentDocuments::parse_list(output, AgentDocumentKind::Memory, &home()).unwrap();
    assert_eq!(1, items.len());
    assert_eq!("tile-cache", items[0].name);
    assert_eq!(some("-home-dev-code-atlas"), items[0].group);
    assert_eq!(
        some("The tile cache is capped at 200 MB."),
        items[0].excerpt
    );
}

#[test]
fn commands_are_named_after_their_file_with_namespaces() {
    let output = "xf-doc /home/dev/.claude/commands/frontend/component.md
description: Make a component
xf-body
xf-end
xf-doc /home/dev/.claude/commands/review.md
xf-body
Review the diff.
xf-end
xf-done";
    let items = AgentDocuments::parse_list(output, AgentDocumentKind::Command, &home()).unwrap();
    assert_eq!(
        owned(&["review", "frontend:component"]),
        items
            .iter()
            .map(|item| item.name.clone())
            .collect::<Vec<_>>()
    );
    assert_eq!(some("frontend"), items.last().unwrap().group);
}

#[test]
fn list_commands_read_front_matter_only_and_quote_the_folder() {
    let odd = AgentHome {
        kind: AgentKind::Claude,
        path: "/home/o'neil/.claude".to_string(),
        binary_installed: true,
    };
    let command = AgentDocuments::list_command(AgentDocumentKind::Skill, &odd);
    assert!(command.starts_with("exec /bin/sh -c '"), "{command}");
    assert!(command.contains("synced/*/*/SKILL.md"));
    assert!(command.contains("head -c 8192"));
    assert!(command.contains("echo xf-done"));
    // The Swift test prints these; here they are checked against what it printed.
    assert_eq!(
        SKILLS_COMMAND,
        AgentDocuments::list_command(AgentDocumentKind::Skill, &home())
    );
    assert_eq!(
        MEMORY_COMMAND,
        AgentDocuments::list_command(AgentDocumentKind::Memory, &home())
    );
    assert_eq!(
        SUBAGENTS_COMMAND,
        AgentDocuments::list_command(AgentDocumentKind::Subagent, &home())
    );
}

#[test]
fn names_for_new_skills_and_subagents() {
    assert_eq!(
        None,
        AgentDocuments::name_problem("release-notes", AgentDocumentKind::Skill)
    );
    assert_eq!(
        some("agent_name_required"),
        AgentDocuments::name_problem("", AgentDocumentKind::Skill)
    );
    assert_eq!(
        some("agent_name_rule"),
        AgentDocuments::name_problem("Release Notes", AgentDocumentKind::Skill)
    );
    assert_eq!(
        some("agent_name_rule"),
        AgentDocuments::name_problem("-lead", AgentDocumentKind::Subagent)
    );
    assert_eq!(
        some("agent_name_rule"),
        AgentDocuments::name_problem(&"a".repeat(65), AgentDocumentKind::Skill)
    );
    assert_eq!(
        some("agent_name_reserved"),
        AgentDocuments::name_problem("synced", AgentDocumentKind::Skill)
    );
    assert_eq!(
        None,
        AgentDocuments::name_problem("synced", AgentDocumentKind::Subagent)
    );

    let location = AgentDocuments::new_location(AgentDocumentKind::Skill, &home(), "release-notes");
    assert_eq!("/home/dev/.claude/skills/release-notes", location.folder);
    assert_eq!("SKILL.md", location.file);
    assert_eq!(
        "reviewer.md",
        AgentDocuments::new_location(AgentDocumentKind::Subagent, &home(), "reviewer").file
    );

    let text = AgentDocuments::new_text(
        AgentDocumentKind::Skill,
        "release-notes",
        "Draft notes: user-visible only",
        "List changes.",
    );
    assert_eq!(
        "---\nname: release-notes\ndescription: \"Draft notes: user-visible only\"\n---\n\nList changes.\n",
        text
    );
}

// Kotlin only: Swift's String rules, which the port follows. Every expectation
// below is what the Swift original returns for the same input.

#[test]
fn the_other_list_commands_are_the_same_as_on_ios() {
    assert_eq!(
        SUBAGENTS_COMMAND.replace("/agents'", "/commands'"),
        AgentDocuments::list_command(AgentDocumentKind::Command, &home())
    );
    assert_eq!(
        SUBAGENTS_COMMAND.replace("/agents'", "/rules'"),
        AgentDocuments::list_command(AgentDocumentKind::Rule, &home())
    );
    let codex = AgentHome {
        kind: AgentKind::Codex,
        path: "/home/dev/.codex/".to_string(),
        binary_installed: true,
    };
    assert_eq!(
        SKILLS_COMMAND.replace("/.claude/", "/.codex/"),
        AgentDocuments::list_command(AgentDocumentKind::Skill, &codex)
    );
    assert_eq!(
        "exec /bin/sh -c 'a; it'\\''s'",
        AgentShell::posix(&["a", "it's"])
    );
}

#[test]
fn quoting_follows_swifts_characters() {
    // A space or a colon with a mark on it is another character.
    assert_eq!(
        "\" \u{301}x\"",
        AgentFrontmatterDocument::encode(" \u{301}x")
    );
    assert_eq!(
        "a: \u{301}b",
        AgentFrontmatterDocument::encode("a: \u{301}b")
    );
    assert_eq!("a:\u{301}", AgentFrontmatterDocument::encode("a:\u{301}"));
    // U+1FEF is canonically a backtick.
    assert_eq!(
        "\"\u{1fef}x\"",
        AgentFrontmatterDocument::encode("\u{1fef}x")
    );
    // Swift's Double reads these, so they are quoted ...
    for number in [
        "0x1A",
        "inf",
        "-Infinity",
        "nan(1)",
        "snan",
        ".5",
        "5.",
        "1e5",
        "+5",
    ] {
        assert_eq!(
            format!("\"{number}\""),
            AgentFrontmatterDocument::encode(number),
            "{number}"
        );
    }
    // ... and not these.
    for word in ["0X1A", "1_000", "nan(a)", "1e", "١٢"] {
        assert_eq!(word, AgentFrontmatterDocument::encode(word), "{word}");
    }
    assert_eq!(
        "\"tab\\there\\r\\x01\\x7F\u{85}\"",
        AgentFrontmatterDocument::encode("tab\there\r\u{1}\u{7f}\u{85}")
    );
}

#[test]
fn names_are_ascii_with_nothing_after() {
    assert_eq!(
        some("agent_name_rule"),
        AgentDocuments::name_problem("abc\n", AgentDocumentKind::Skill)
    );
    assert_eq!(
        some("agent_name_rule"),
        AgentDocuments::name_problem("a\u{301}", AgentDocumentKind::Skill)
    );
    assert_eq!(
        None,
        AgentDocuments::name_problem(&"a".repeat(64), AgentDocumentKind::Skill)
    );
    assert_eq!(
        some("agent_name_reserved"),
        AgentDocuments::name_problem("anthropic-skills-x", AgentDocumentKind::Skill)
    );
}

#[test]
fn block_scalars_and_quoted_values_read_as_on_ios() {
    let document = AgentFrontmatterDocument::from_text(
        &("---\ndescription: |\n    deeper\n      more\n    back\n\n\n  less\n".to_string()
            + "name: \"esc \\x41 \\U0001F600 \\xZZ \\q end\"\nlicense: a # c\nmodel:\n  foo: bar\n---\n"),
    );
    assert_eq!(
        some("deeper\n  more\nback\n\n\nless"),
        document.value("description")
    );
    assert_eq!(some("esc A \u{1F600}  q end"), document.value("name"));
    assert_eq!(some("a"), document.value("license"));
    assert_eq!(None, document.value("model"), "Reads as a map");
    // Kotlin checks that `copy()` is another object; a clone always is, and
    // changing it leaves the original alone.
    let mut copy = document.clone();
    assert_eq!(document, copy);
    copy.body = "changed".to_string();
    assert_ne!(document, copy);
}

const SKILLS_COMMAND: &str = r#"exec /bin/sh -c 'r='\''/home/dev/.claude/skills'\''; for f in "$r"/*/SKILL.md "$r"/synced/*/*/SKILL.md; do [ -f "$f" ] || continue; echo "xf-doc $f"; awk '\''NR==1 { if ($0 ~ /^---[ \t\r]*$/) { fm=1; next } } fm==1 && /^---[ \t\r]*$/ { fm=2; print "xf-body"; next } fm==1 { print; next } fm==0 { fm=2; print "xf-body" } fm==2 && NF>0 { print; n++; if (n>=3) exit }'\'' "$f" 2>/dev/null | head -c 8192; echo; echo xf-end; done; echo xf-done'"#;
const MEMORY_COMMAND: &str = r#"exec /bin/sh -c 'r='\''/home/dev/.claude/projects'\''; for f in "$r"/*/memory/*.md; do [ -f "$f" ] || continue; echo "xf-doc $f"; awk '\''NR==1 { if ($0 ~ /^---[ \t\r]*$/) { fm=1; next } } fm==1 && /^---[ \t\r]*$/ { fm=2; print "xf-body"; next } fm==1 { print; next } fm==0 { fm=2; print "xf-body" } fm==2 && NF>0 { print; n++; if (n>=3) exit }'\'' "$f" 2>/dev/null | head -c 8192; echo; echo xf-end; done; echo xf-done'"#;
const SUBAGENTS_COMMAND: &str = r#"exec /bin/sh -c 'r='\''/home/dev/.claude/agents'\''; find "$r" -type f -name '\''*.md'\'' 2>/dev/null | sort | while IFS= read -r f; do [ -f "$f" ] || continue; echo "xf-doc $f"; awk '\''NR==1 { if ($0 ~ /^---[ \t\r]*$/) { fm=1; next } } fm==1 && /^---[ \t\r]*$/ { fm=2; print "xf-body"; next } fm==1 { print; next } fm==0 { fm=2; print "xf-body" } fm==2 && NF>0 { print; n++; if (n>=3) exit }'\'' "$f" 2>/dev/null | head -c 8192; echo; echo xf-end; done; echo xf-done'"#;
