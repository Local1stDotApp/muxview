// Port of agent/transcript/MarkdownDocumentTest.kt in
// android/agent-core/src/test/kotlin/app/local1st/muxview. Blocks port
// `apple/Tests/MuxviewCoreTests/MarkdownDocumentTests.swift`; inline runs
// cover what iOS gets from Foundation.

use muxview_core::*;

fn heading(level: i32, text: &str) -> MarkdownBlock {
    MarkdownBlock::Heading(MarkdownBlockHeading {
        level,
        text: text.into(),
    })
}

fn paragraph(text: &str) -> MarkdownBlock {
    MarkdownBlock::Paragraph { text: text.into() }
}

fn item(depth: i32, marker: MarkdownBlockMarker, text: &str) -> MarkdownBlock {
    MarkdownBlock::ListItem(MarkdownBlockListItem {
        depth,
        marker,
        text: text.into(),
    })
}

fn ordered(number: &str) -> MarkdownBlockMarker {
    MarkdownBlockMarker::Ordered {
        number: number.into(),
    }
}

fn code(language: Option<&str>, text: &str) -> MarkdownBlock {
    MarkdownBlock::Code {
        language: language.map(Into::into),
        text: text.into(),
    }
}

fn run(text: &str) -> MarkdownInlineRun {
    MarkdownInlineRun::new(text)
}

fn strong(text: &str) -> MarkdownInlineRun {
    MarkdownInlineRun {
        strong: true,
        ..run(text)
    }
}

fn emphasis(text: &str) -> MarkdownInlineRun {
    MarkdownInlineRun {
        emphasis: true,
        ..run(text)
    }
}

fn code_run(text: &str) -> MarkdownInlineRun {
    MarkdownInlineRun {
        code: true,
        ..run(text)
    }
}

fn linked(run: MarkdownInlineRun, link: &str) -> MarkdownInlineRun {
    MarkdownInlineRun {
        link: Some(link.into()),
        ..run
    }
}

#[test]
fn blocks() {
    let source = [
        "# Plan",
        "",
        "First line",
        "wraps here.",
        "",
        "## Tasks",
        "- [x] Done item",
        "- [ ] Open item",
        "  continued",
        "* plain",
        "  1. nested",
        "",
        "> quoted",
        "> more",
        "",
        "---",
        "```swift",
        "let a = 1",
        "# not a heading",
        "```",
    ]
    .join("\n");
    assert_eq!(
        MarkdownDocument::parse(&source),
        vec![
            heading(1, "Plan"),
            paragraph("First line wraps here."),
            heading(2, "Tasks"),
            item(
                0,
                MarkdownBlockMarker::Task {
                    checked: true,
                    line: 6
                },
                "Done item"
            ),
            item(
                0,
                MarkdownBlockMarker::Task {
                    checked: false,
                    line: 7
                },
                "Open item continued"
            ),
            item(0, MarkdownBlockMarker::Bullet, "plain"),
            item(1, ordered("1."), "nested"),
            MarkdownBlock::Quote {
                text: "quoted more".into()
            },
            MarkdownBlock::Rule,
            code(Some("swift"), "let a = 1\n# not a heading"),
        ]
    );
}

#[test]
fn table() {
    let source = "| A | B |\n|---|:-:|\n| 1 | 2 |\n| 3 |  |\nafter";
    assert_eq!(
        MarkdownDocument::parse(source),
        vec![
            MarkdownBlock::Table {
                header: vec!["A".into(), "B".into()],
                rows: vec![vec!["1".into(), "2".into()], vec!["3".into(), "".into()]],
            },
            paragraph("after"),
        ]
    );
}

#[test]
fn not_quite_markup() {
    assert_eq!(
        MarkdownDocument::parse("#hashtag"),
        vec![paragraph("#hashtag")]
    );
    assert_eq!(MarkdownDocument::parse("-dash"), vec![paragraph("-dash")]);
    assert_eq!(
        MarkdownDocument::parse("- [link](x)"),
        vec![item(0, MarkdownBlockMarker::Bullet, "[link](x)")]
    );
    assert_eq!(
        MarkdownDocument::parse("2026. A year"),
        vec![item(0, ordered("2026."), "A year")]
    );
    assert_eq!(
        MarkdownDocument::parse("## Title ##"),
        vec![heading(2, "Title")]
    );
    assert_eq!(
        MarkdownDocument::parse("```\nopen fence"),
        vec![code(None, "open fence")]
    );
}

/// The plan Codex 0.169 wrote in the lab (inside `<proposed_plan>`), as the
/// Android shot showed it raw.
#[test]
fn codex_plan() {
    let plan = "# Add hello.sh\n\n### Summary\n- Add `hello.sh` with a `#!/bin/sh` shebang.\n"
        .to_string()
        + "- Make the script executable.\n\n### Test plan\n- Check that `./hello.sh` prints `Hello, world!`.";
    assert_eq!(
        MarkdownDocument::parse(&plan),
        vec![
            heading(1, "Add hello.sh"),
            heading(3, "Summary"),
            item(
                0,
                MarkdownBlockMarker::Bullet,
                "Add `hello.sh` with a `#!/bin/sh` shebang."
            ),
            item(
                0,
                MarkdownBlockMarker::Bullet,
                "Make the script executable."
            ),
            heading(3, "Test plan"),
            item(
                0,
                MarkdownBlockMarker::Bullet,
                "Check that `./hello.sh` prints `Hello, world!`."
            ),
        ]
    );
}

#[test]
fn inline_styles() {
    assert_eq!(
        MarkdownInline::runs("a **bold** and *em* and `code`"),
        vec![
            run("a "),
            strong("bold"),
            run(" and "),
            emphasis("em"),
            run(" and "),
            code_run("code"),
        ]
    );
    assert_eq!(MarkdownInline::runs("__strong__"), vec![strong("strong")]);
    assert_eq!(
        MarkdownInline::runs("***both***"),
        vec![MarkdownInlineRun {
            strong: true,
            emphasis: true,
            ..run("both")
        }]
    );
    assert_eq!(
        MarkdownInline::runs("~~gone~~"),
        vec![MarkdownInlineRun {
            strike: true,
            ..run("gone")
        }]
    );
    assert_eq!(
        MarkdownInline::runs("*a **b** c*"),
        vec![
            emphasis("a "),
            MarkdownInlineRun {
                strong: true,
                emphasis: true,
                ..run("b")
            },
            emphasis(" c"),
        ]
    );
}

#[test]
fn inline_leaves_plain_text_alone() {
    // Intraword underscores, lone stars, unclosed markers and maths stay as written.
    assert_eq!(
        MarkdownInline::runs("snake_case_name"),
        vec![run("snake_case_name")]
    );
    // `__init__` opens after a space and closes before `.`: strong, as GitHub shows it.
    assert_eq!(
        MarkdownInline::runs("see __init__.py"),
        vec![run("see "), strong("init"), run(".py")]
    );
    assert_eq!(MarkdownInline::runs("2 * 3 * 4"), vec![run("2 * 3 * 4")]);
    assert_eq!(
        MarkdownInline::runs("**open and `tick"),
        vec![run("**open and `tick")]
    );
    assert_eq!(MarkdownInline::runs("~one~"), vec![run("~one~")]);
    assert_eq!(
        MarkdownInline::runs("\\*star\\* and [x]"),
        vec![run("*star* and [x]")]
    );
}

#[test]
fn inline_code_keeps_markers() {
    assert_eq!(
        MarkdownInline::runs("run `a **b** _c_` now"),
        vec![run("run "), code_run("a **b** _c_"), run(" now")]
    );
    assert_eq!(
        MarkdownInline::runs("`` x `y` z ``"),
        vec![code_run("x `y` z")]
    );
    assert_eq!(
        MarkdownInline::runs("in **bold `code`**"),
        vec![
            run("in "),
            strong("bold "),
            MarkdownInlineRun {
                strong: true,
                code: true,
                ..run("code")
            },
        ]
    );
}

#[test]
fn inline_links() {
    assert_eq!(
        MarkdownInline::runs("See [the docs](https://example.com/a_(b) \"Title\")."),
        vec![
            run("See "),
            linked(run("the docs"), "https://example.com/a_(b)"),
            run("."),
        ]
    );
    // Codex links files by path: the words stay, the target is no web page.
    let file = MarkdownInline::runs("Created [hello.sh](/Users/Shared/codexlab/hello.sh).");
    assert_eq!(
        file,
        vec![
            run("Created "),
            linked(run("hello.sh"), "/Users/Shared/codexlab/hello.sh"),
            run("."),
        ]
    );
    assert!(!MarkdownInline::is_openable(
        "/Users/Shared/codexlab/hello.sh"
    ));
    assert!(MarkdownInline::is_openable("https://example.com"));
    assert!(MarkdownInline::is_openable("mailto:someone@example.com"));
    assert_eq!(
        MarkdownInline::runs("<https://example.com>"),
        vec![linked(run("https://example.com"), "https://example.com")]
    );
    assert_eq!(
        MarkdownInline::runs("<div> stays"),
        vec![run("<div> stays")]
    );
    assert_eq!(
        MarkdownInline::runs("a [**bold** link](https://x.io)"),
        vec![
            run("a "),
            linked(strong("bold"), "https://x.io"),
            linked(run(" link"), "https://x.io"),
        ]
    );
    assert_eq!(
        MarkdownInline::runs("![alt text](pic.png)"),
        vec![run("alt text")]
    );
    assert_eq!(
        MarkdownInline::runs("[not a link] (x)"),
        vec![run("[not a link] (x)")]
    );
}
