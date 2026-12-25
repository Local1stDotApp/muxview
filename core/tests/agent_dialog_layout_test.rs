//! Claude Code's dialogs as
//! `herdr agent read --source visible` returned them from Claude Code
//! 2.1.337 (119 columns), sorted for the native card.

use muxview_core::prelude::Regex;
use muxview_core::*;

fn rule() -> String {
    "─".repeat(119)
}

fn dashes() -> String {
    "╌".repeat(119)
}

fn screen(lines: &[&str]) -> String {
    lines.join("\n")
}

fn layout(text: &str) -> AgentDialogLayout {
    AgentDialogLayout::claude(text).unwrap_or_else(|| panic!("no layout for:\n{text}"))
}

fn title(text: &str, note: Option<&str>) -> AgentDialogLayoutPart {
    AgentDialogLayoutPart::Title {
        text: text.to_string(),
        note: note.map(str::to_string),
    }
}

fn text(text: &str) -> AgentDialogLayoutPart {
    AgentDialogLayoutPart::Text {
        text: text.to_string(),
    }
}

fn question(text: &str) -> AgentDialogLayoutPart {
    AgentDialogLayoutPart::Question {
        text: text.to_string(),
    }
}

fn tabs(text: &str) -> AgentDialogLayoutPart {
    AgentDialogLayoutPart::Tabs {
        text: text.to_string(),
    }
}

fn code(lines: Vec<AgentDialogLayoutCodeLine>) -> AgentDialogLayoutPart {
    AgentDialogLayoutPart::Code { lines }
}

fn plain(text: &str) -> AgentDialogLayoutCodeLine {
    AgentDialogLayoutCodeLine::Plain {
        text: text.to_string(),
    }
}

fn added(text: &str) -> AgentDialogLayoutCodeLine {
    AgentDialogLayoutCodeLine::Added {
        text: text.to_string(),
    }
}

fn removed(text: &str) -> AgentDialogLayoutCodeLine {
    AgentDialogLayoutCodeLine::Removed {
        text: text.to_string(),
    }
}

fn labels(layout: &AgentDialogLayout) -> Vec<String> {
    layout.choices.iter().map(|it| it.label.clone()).collect()
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| item.to_string()).collect()
}

#[test]
fn an_edit_shows_its_diff_question_and_choices() {
    let (rule, dashes) = (rule(), dashes());
    let text_ = screen(&[
        "⏺ Update(Sources/Map/TileCache.swift)",
        "",
        &rule,
        " Edit file",
        " Sources/Map/TileCache.swift",
        "",
        &dashes,
        "  4",
        "  5  /// Keeps map tiles on disk between launches.",
        "  6  final class TileCache {",
        "  7 -    let capacity = 200 * MB",
        "  7 +    let capacity = 500 * MB",
        "  8      private var used = 0",
        &dashes,
        "",
        " Do you want to make this edit to TileCache.swift?",
        " ❯ 1. Yes",
        "   2. Yes, and switch to accept edits (auto-approve file edits and common file commands) for this session (shift+tab)",
        "   3. No",
        "",
        " Esc to cancel · Tab to amend · ctrl+x r to report unwanted prompt",
    ]);
    let layout = layout(&text_);
    assert_eq!(
        vec![
            title("Edit file", None),
            text("Sources/Map/TileCache.swift"),
            code(vec![
                plain("4"),
                plain("5  /// Keeps map tiles on disk between launches."),
                plain("6  final class TileCache {"),
                removed("7 -    let capacity = 200 * MB"),
                added("7 +    let capacity = 500 * MB"),
                plain("8      private var used = 0"),
            ]),
            question("Do you want to make this edit to TileCache.swift?"),
        ],
        layout.parts
    );
    assert_eq!(
        strings(&[
            "Yes",
            "Yes, and switch to accept edits (auto-approve file edits and common file commands) for this session",
            "No",
        ]),
        labels(&layout)
    );
    assert_eq!(
        vec![
            Some("1".to_string()),
            Some("2".to_string()),
            Some("3".to_string())
        ],
        layout
            .choices
            .iter()
            .map(|it| it.key.clone())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        vec![None, Some("shift+tab".to_string()), None],
        layout
            .choices
            .iter()
            .map(|it| it.hint.clone())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        vec![true, false, false],
        layout
            .choices
            .iter()
            .map(|it| it.marked)
            .collect::<Vec<_>>()
    );
    assert_eq!(
        Some("Esc to cancel · Tab to amend · ctrl+x r to report unwanted prompt".to_string()),
        layout.footer
    );
    assert_eq!(strings(&["2"]), layout.keys(&layout.choices[1]));
}

#[test]
fn a_bash_command_keeps_its_description_and_the_choice_note() {
    let (rule, dashes) = (rule(), dashes());
    let text_ = screen(&[
        &rule,
        " Bash command",
        " Create build.log and print ok",
        "",
        &dashes,
        " touch build.log && echo ok",
        &dashes,
        "",
        " Do you want to proceed?",
        " ❯ 1. Yes",
        "   2. Yes, and always allow access to /home/dev/atlas from this project",
        "   3. Yes, and switch to auto mode · auto mode handles these prompts for you",
        "   4. No",
        "",
        " Esc to cancel · Tab to amend · ctrl+x r to report unwanted prompt",
    ]);
    let layout = layout(&text_);
    assert_eq!(
        vec![
            title("Bash command", None),
            text("Create build.log and print ok"),
            code(vec![plain("touch build.log && echo ok")]),
            question("Do you want to proceed?"),
        ],
        layout.parts
    );
    assert_eq!("Yes, and switch to auto mode", layout.choices[2].label);
    assert_eq!(
        Some("auto mode handles these prompts for you".to_string()),
        layout.choices[2].note
    );
    assert_eq!(
        "Yes, and always allow access to /home/dev/atlas from this project",
        layout.choices[1].label
    );
    assert_eq!(4, layout.choices.len());
}

#[test]
fn a_fetch_title_keeps_the_hint_at_its_far_end() {
    let (rule, dashes) = (rule(), dashes());
    let title_line = " Fetch · from the web-fetch agent".to_string()
        + &" ".repeat(51)
        + "ctrl+x r to report unwanted prompt";
    let text_ = screen(&[
        &rule,
        &title_line,
        " Claude wants to fetch content from example.com",
        "",
        &dashes,
        " url: https://example.com/",
        " │ prompt: Return only the exact text content of the page's <title> element. Output nothing else.",
        &dashes,
        "",
        " Do you want to allow Claude to fetch this content?",
        " ❯ 1. Yes",
        "   2. Yes, and don't ask again for example.com",
        "   3. No, and tell Claude what to do differently (esc)",
    ]);
    let layout = layout(&text_);
    assert_eq!(
        Some(&title(
            "Fetch · from the web-fetch agent",
            Some("ctrl+x r to report unwanted prompt")
        )),
        layout.parts.first()
    );
    assert_eq!(
        code(vec![
            plain("url: https://example.com/"),
            plain(
                "│ prompt: Return only the exact text content of the page's <title> element. Output nothing else."
            ),
        ]),
        layout.parts[2]
    );
    assert_eq!(
        "No, and tell Claude what to do differently",
        layout.choices[2].label
    );
    assert_eq!(Some("esc".to_string()), layout.choices[2].hint);
    assert_eq!(None, layout.footer);
}

#[test]
fn a_question_keeps_descriptions_and_sets_chat_apart() {
    let rule = rule();
    let text_ = screen(&[
        "⏺ Asking which size you want.",
        &rule,
        " ☐ Cache size",
        "",
        "Which cache capacity should TileCache use?",
        "",
        "❯ 1. 100 MB",
        "     Smaller on-disk tile cache; less storage used, more re-downloads.",
        "  2. 500 MB",
        "     Mid-sized tile cache; the change you asked for earlier.",
        "  3. 1 GB",
        "     Largest option; most offline tiles kept, uses the most storage.",
        "  4. Type something.",
        &rule,
        "  5. Chat about this",
        "",
        "Enter to select · ↑/↓ to navigate · Esc to cancel",
    ]);
    let layout = layout(&text_);
    assert_eq!(
        vec![
            tabs("☐ Cache size"),
            question("Which cache capacity should TileCache use?")
        ],
        layout.parts
    );
    assert_eq!(
        strings(&[
            "100 MB",
            "500 MB",
            "1 GB",
            "Type something.",
            "Chat about this"
        ]),
        labels(&layout)
    );
    assert_eq!(
        Some("Smaller on-disk tile cache; less storage used, more re-downloads.".to_string()),
        layout.choices[0].detail
    );
    assert_eq!(None, layout.choices[3].detail);
    assert_eq!(
        vec![false, false, false, false, true],
        layout
            .choices
            .iter()
            .map(|it| it.set_apart)
            .collect::<Vec<_>>()
    );
    assert_eq!(
        Some("Enter to select · ↑/↓ to navigate · Esc to cancel".to_string()),
        layout.footer
    );
}

#[test]
fn a_multi_select_question_has_boxes_and_a_next_entry() {
    let rule = rule();
    let text_ = screen(&[
        &rule,
        "←  ☒ Platforms  ☐ Eviction  ✔ Submit  →",
        "",
        "Which platforms should the tile cache support?",
        "",
        "❯ 1. [ ] iOS",
        "         Support the iOS platform.",
        "  2. [✔] Android",
        "         Support the Android platform.",
        "  3. [ ] macOS",
        "         Support the macOS platform.",
        "  4. [ ] Type something",
        "     Next",
        &rule,
        "  5. Chat about this",
        "",
        "Enter to select · Tab/Arrow keys to navigate · Esc to cancel",
    ]);
    let layout = layout(&text_);
    assert_eq!(
        Some(&tabs("←  ☒ Platforms  ☐ Eviction  ✔ Submit  →")),
        layout.parts.first()
    );
    assert_eq!(
        strings(&[
            "iOS",
            "Android",
            "macOS",
            "Type something",
            "Next",
            "Chat about this"
        ]),
        labels(&layout)
    );
    assert_eq!(
        vec![
            Some(false),
            Some(true),
            Some(false),
            Some(false),
            None,
            None
        ],
        layout
            .choices
            .iter()
            .map(|it| it.checked)
            .collect::<Vec<_>>()
    );
    assert_eq!(
        vec![
            Some("1".to_string()),
            Some("2".to_string()),
            Some("3".to_string()),
            Some("4".to_string()),
            None,
            Some("5".to_string())
        ],
        layout
            .choices
            .iter()
            .map(|it| it.key.clone())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        Some("Support the Android platform.".to_string()),
        layout.choices[1].detail
    );
    // Next has no digit: down from the marked choice, then Enter.
    assert_eq!(
        strings(&["down", "down", "down", "down", "enter"]),
        layout.keys(&layout.choices[4])
    );
}

#[test]
fn the_review_of_answers_keeps_its_list() {
    let rule = rule();
    let text_ = screen(&[
        &rule,
        "←  ☒ Platforms  ☐ Eviction  ✔ Submit  →",
        "",
        "Review your answers",
        "",
        "⚠ Some questions are unanswered",
        "",
        " ● Which platforms should the tile cache support?",
        "   → Android",
        "",
        "❯ 1. Submit answers",
        "  2. Cancel",
    ]);
    let layout = layout(&text_);
    assert_eq!(
        vec![
            tabs("←  ☒ Platforms  ☐ Eviction  ✔ Submit  →"),
            title("Review your answers", None),
            text("⚠ Some questions are unanswered"),
            text("● Which platforms should the tile cache support?\n→ Android"),
        ],
        layout.parts
    );
    assert_eq!(strings(&["Submit answers", "Cancel"]), labels(&layout));
}

#[test]
fn a_plan_approval_keeps_the_feedback_line_under_its_choice() {
    let inner = "  ".to_string() + &"─".repeat(115);
    let text_ = screen(&[
        "  ╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌",
        "",
        &inner,
        "   Would you like to proceed?",
        "",
        "   ❯ 1. Yes, and use auto mode",
        "     2. Yes, manually approve edits",
        "     3. Tell Claude what to change",
        "        shift+tab to approve with this feedback",
        "",
        "   ctrl+g to edit in VS Code · ~/…/plan-making-the-tilecache-configurable.md",
    ]);
    let layout = layout(&text_);
    assert_eq!(vec![question("Would you like to proceed?")], layout.parts);
    assert_eq!(
        strings(&[
            "Yes, and use auto mode",
            "Yes, manually approve edits",
            "Tell Claude what to change"
        ]),
        labels(&layout)
    );
    assert_eq!(
        Some("shift+tab to approve with this feedback".to_string()),
        layout.choices[2].detail
    );
    assert_eq!(
        Some(
            "ctrl+g to edit in VS Code · ~/…/plan-making-the-tilecache-configurable.md".to_string()
        ),
        layout.footer
    );
}

#[test]
fn a_label_the_terminal_wrapped_stays_one_label() {
    // 73 columns: the accept-edits choice wraps under itself.
    let narrow = "─".repeat(73);
    let dashed = "╌".repeat(73);
    let text_ = screen(&[
        &narrow,
        " Create file",
        " hello.txt",
        &dashed,
        "  1 hi",
        &dashed,
        " Do you want to create hello.txt?",
        " ❯ 1. Yes",
        "   2. Yes, and switch to accept edits (auto-approve file edits and common",
        "      file commands) for this session (shift+tab)",
        "   3. No",
        "",
        " Esc to cancel · Tab to amend",
    ]);
    let layout = layout(&text_);
    assert_eq!(
        "Yes, and switch to accept edits (auto-approve file edits and common file commands) for this session",
        layout.choices[1].label
    );
    assert_eq!(Some("shift+tab".to_string()), layout.choices[1].hint);
    assert_eq!(None, layout.choices[1].detail);
    assert_eq!(
        vec![
            title("Create file", None),
            text("hello.txt"),
            code(vec![plain("1 hi")]),
            question("Do you want to create hello.txt?"),
        ],
        layout.parts
    );
}

#[test]
fn a_tall_bash_command_whose_top_scrolled_off_keeps_its_warning() {
    let text_ = screen(&[
        "   │ out = {}",
        "   │ for name in names:",
        "   │     time.sleep(1.0)",
        "   │ rm -f $D/*.png $D/*.mp4",
        " ╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌",
        "   Dangerous rm operation on possibly-empty variable path: $D/*.png in",
        "   `rm -f $D/*.png $D/*.mp4` (rewrite it as \"${D:?}\"/*.png or use a",
        "   literal path)",
        "",
        " Do you want to proceed?",
        " ❯ 1. Yes",
        "   2. No",
        "",
        " Esc to cancel · Tab to amend · ctrl+x ctrl+k twice to stop background …",
    ]);
    let layout = layout(&text_);
    assert_eq!(
        vec![
            // The gutter the terminal draws down the command is left to the
            // card's block.
            code(vec![
                plain("out = {}"),
                plain("for name in names:"),
                plain("    time.sleep(1.0)"),
                plain("rm -f $D/*.png $D/*.mp4"),
            ]),
            text(
                &("Dangerous rm operation on possibly-empty variable path: $D/*.png in `rm -f $D/*.png $D/*.mp4` "
                    .to_string()
                    + "(rewrite it as \"${D:?}\"/*.png or use a literal path)")
            ),
            question("Do you want to proceed?"),
        ],
        layout.parts
    );
    assert_eq!(strings(&["Yes", "No"]), labels(&layout));
}

#[test]
fn dialogs_without_numbered_choices_keep_the_terminal_card() {
    let rule = rule();
    // The folder trust question numbers nothing; the arrows pick there.
    let trust = screen(&[
        &rule,
        " Accessing workspace:",
        "",
        " /home/dev/atlas",
        "",
        " Claude Code'll be able to read, edit, and execute files here.",
        "",
        " ❯ No, exit",
        "   Yes, I trust this folder",
        "",
        " Enter to confirm · Esc to cancel",
    ]);
    assert_eq!(None, AgentDialogLayout::claude(&trust));
    // Numbers out of order: something else is on screen.
    assert_eq!(
        None,
        AgentDialogLayout::claude(&screen(&[&rule, " Pick", " ❯ 2. Two", "   3. Three"]))
    );
    assert_eq!(
        None,
        AgentDialogLayout::claude(&screen(&[&rule, " Esc to interrupt"]))
    );
}

/// The question before a workflow, from 2.1.358. It numbers the workflow's
/// phases over its own choices.
fn workflow_question() -> String {
    screen(&[
        "● Workflow(Draft the release notes)",
        "",
        &rule(),
        " Run a dynamic workflow?",
        "",
        "  Draft the release notes",
        "",
        "  Phases:",
        "    1. Read",
        "       · \"Read the changes since the last tag and note what a reader would see\"  · \"Read the open reports and say which",
        "  of them the changes close\"  +2 more",
        "    2. Check",
        "    3. Write",
        "    4. Review",
        "",
        "  Dynamic workflows can use a lot of tokens quickly by running many subagents in parallel — which counts against your",
        "  usage limit. Stop a running workflow at any time with /workflows, or disable dynamic workflows in /config.",
        "",
        "  ❯ 1. Yes, run it",
        "    2. View raw script",
        "    3. No",
        "",
        "  tab to amend · esc to cancel",
        "  ctrl+g to edit script in $EDITOR",
    ])
}

#[test]
fn a_workflows_numbered_phases_are_no_choices() {
    let text_ = workflow_question();
    let layout = layout(&text_);
    let about = "Dynamic workflows can use a lot of tokens quickly by running many subagents in parallel — \
        which counts against your usage limit. Stop a running workflow at any time with /workflows, \
        or disable dynamic workflows in /config.";
    assert_eq!(
        vec![
            title("Run a dynamic workflow?", None),
            text("Draft the release notes"),
            text(
                "Phases:\n\
                 1. Read · \"Read the changes since the last tag and note what a reader would see\"  · \
                 \"Read the open reports and say which of them the changes close\"  +2 more\n\
                 2. Check\n3. Write\n4. Review"
            ),
            text(about),
        ],
        layout.parts
    );
    assert_eq!(
        strings(&["Yes, run it", "View raw script", "No"]),
        labels(&layout)
    );
    let keys: Vec<Vec<String>> = layout.choices.iter().map(|it| layout.keys(it)).collect();
    assert_eq!(
        vec![strings(&["1"]), strings(&["2"]), strings(&["3"])],
        keys
    );
    assert_eq!(
        Some("tab to amend · esc to cancel\nctrl+g to edit script in $EDITOR"),
        layout.footer.as_deref()
    );
    assert_every_word_lands(&text_);

    // The terminal card's buttons and where it opens go by the choices too.
    let dialog = AgentScreenText::dialog(&text_, 60);
    assert_eq!(
        strings(&["1", "2", "3"]),
        AgentScreenText::choice_keys(&dialog)
    );
    assert_eq!(Some(1), AgentScreenText::marked_choice(&dialog));
    let opens = AgentScreenText::question_line(&dialog).expect("a question") as usize;
    let first = dialog.lines().nth(opens).expect("its line");
    assert!(
        first.trim_start().starts_with("Dynamic workflows can"),
        "{first}"
    );
    // The marker on another choice changes none of it.
    let moved = dialog
        .replace("❯ 1. Yes", "  1. Yes")
        .replace("  3. No", "❯ 3. No");
    assert_eq!(
        strings(&["1", "2", "3"]),
        AgentScreenText::choice_keys(&moved)
    );
    assert_eq!(Some(3), AgentScreenText::marked_choice(&moved));
}

#[test]
fn a_workflows_script_is_the_code_it_asks_about() {
    let (rule, dashes) = (rule(), dashes());
    let text_ = screen(&[
        &rule,
        " Run a dynamic workflow?",
        "",
        "  Draft the release notes",
        "",
        &format!("  {}", &dashes[..dashes.len() - 3 * 4]),
        "     1 phase(\"Read\")",
        "     2 const notes = await agent(\"Read the changes\")",
        "     3 return notes",
        &format!("  {}", &dashes[..dashes.len() - 3 * 4]),
        "",
        "  Dynamic workflows can use a lot of tokens quickly.",
        "",
        "  ❯ 1. Yes, run it",
        "    2. View workflow summary",
        "    3. No",
        "",
        "  tab to amend · esc to cancel",
    ]);
    let layout = layout(&text_);
    assert_eq!(
        vec![
            title("Run a dynamic workflow?", None),
            text("Draft the release notes"),
            code(vec![
                plain("1 phase(\"Read\")"),
                plain("2 const notes = await agent(\"Read the changes\")"),
                plain("3 return notes"),
            ]),
            text("Dynamic workflows can use a lot of tokens quickly."),
        ],
        layout.parts
    );
    assert_eq!(
        strings(&["Yes, run it", "View workflow summary", "No"]),
        labels(&layout)
    );
}

#[test]
fn a_plans_numbered_steps_are_no_choices() {
    let (rule, dashes) = (rule(), dashes());
    let text_ = screen(&[
        &rule,
        " Ready to code?",
        "",
        " Here is Claude's plan:",
        &dashes,
        " Keep map tiles longer",
        "",
        " 1. Raise the capacity",
        " 2. Drop the oldest tiles first",
        " 3. Count what is used",
        " 4. Test it with a full cache",
        &dashes,
        "",
        " Claude has written up a plan and is ready to execute. Would you like to proceed?",
        "",
        " ❯ 1. Yes, and use auto mode",
        "   2. Yes, manually approve edits",
        "   3. No, keep planning",
    ]);
    let layout = layout(&text_);
    assert_eq!(
        strings(&[
            "Yes, and use auto mode",
            "Yes, manually approve edits",
            "No, keep planning"
        ]),
        labels(&layout)
    );
    assert_eq!(
        Some(&title("Ready to code?", None)),
        layout.parts.first(),
        "{layout:?}"
    );
    assert_eq!(
        Some(&question(
            "Claude has written up a plan and is ready to execute. Would you like to proceed?"
        )),
        layout.parts.last()
    );
    assert_every_word_lands(&text_);
    assert_eq!(
        strings(&["1", "2", "3"]),
        AgentScreenText::choice_keys(&AgentScreenText::dialog(&text_, 60))
    );
}

/// Claude Code draws a rule of its own between the plan and the question about
/// it, set in under a panel's edge, and at the left where it draws without the
/// terminal's alternate screen.
#[test]
fn a_plan_comes_with_the_question_about_it() {
    let (rule, dashes) = (rule(), dashes());
    let head = [" Ready to code?", " Here is Claude's plan:", "", &dashes];
    let plan = [
        "Paint the shed",
        "",
        "1. Sand it",
        "",
        "---",
        "",
        "low medium high",
    ];
    let asked = [
        " Would you like to proceed?",
        "",
        " ❯ 1. Yes, and use auto mode",
        "   2. Yes, manually approve edits",
        "   3. Tell Claude what to change",
        "",
        " esc to cancel",
    ];
    let lines: Vec<String> = plan.iter().map(|line| format!(" {line}")).collect();
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let above = ["● On it.", "", &rule, "❯ An older box", &rule, ""];
    let (edge, inner) = ("▔".repeat(80), format!("  {}", "─".repeat(76)));
    let end = [dashes.as_str(), ""];
    for (top, inner) in [(&edge, &inner), (&rule, &rule)] {
        let whole = [
            &above,
            &[top.as_str()][..],
            &head,
            &lines,
            &end,
            &[inner],
            &asked,
        ]
        .concat();
        // In a window too low for all of it.
        let cut = [&lines[2..], &end, &[inner], &asked].concat();
        for (shown, plan, title) in [(whole, &plan[..], true), (cut, &plan[2..], false)] {
            let shown = screen(&shown);
            let layout = layout(&shown);
            let words = strings(&[
                "Yes, and use auto mode",
                "Yes, manually approve edits",
                "Tell Claude what to change",
            ]);
            assert_eq!(words, labels(&layout), "{shown}");
            let parts = layout.parts;
            assert_eq!(Some(&question("Would you like to proceed?")), parts.last());
            let first = title.then(|| self::title("Ready to code?", None));
            assert_eq!(first.as_ref(), parts.first().filter(|_| title));
            let dialog = AgentScreenText::dialog(&shown, 60);
            for line in plan {
                assert!(dialog.contains(line), "{line}\n{dialog}");
            }
            assert!(!dialog.contains("older box"), "{dialog}");
            assert_eq!(
                strings(&["1", "2", "3"]),
                AgentScreenText::choice_keys(&dialog)
            );
        }
    }
}

/// A comment in a file to write may have a line of nothing but dashes, as wide
/// as the terminal: what is above it is asked about too.
#[test]
fn a_rule_in_what_is_asked_about_is_not_its_top() {
    let (rule, dashes) = (rule(), dashes());
    let wrapped = format!("    {}", "─".repeat(110));
    let shown = screen(&[
        "● On it.",
        &rule,
        " Create file",
        " beds.rs",
        "",
        &dashes,
        "  1 fn clear() {}",
        "  2 // ─────────────",
        &wrapped,
        "  3 fn sow() {}",
        &dashes,
        "",
        " Do you want to create beds.rs?",
        " ❯ 1. Yes",
        "   2. No",
        "",
        " esc to cancel",
    ]);
    let layout = layout(&shown);
    assert_eq!(Some(&title("Create file", None)), layout.parts.first());
    let dialog = AgentScreenText::dialog(&shown, 60);
    assert!(
        dialog.contains("fn clear()") && dialog.contains("fn sow()"),
        "{dialog}"
    );
    assert!(!dialog.contains("On it"), "{dialog}");
}

/// Chinese and other wide text wraps between any two characters, and Claude Code
/// leaves two columns free.
#[test]
fn a_wrapped_wide_label_stays_one() {
    let shown = screen(&[
        &"─".repeat(50),
        " Ask · 颜色",
        "",
        "  │ 棚子和新铺的小路今年春天要刷成什么颜色，需要",
        "  │ 先把旧的漆皮全部刮干净再刷两遍吗？",
        "  ❯ 1. 红色油漆去年春天剩下的可以刷两遍但是需要",
        "       先把旧的漆皮全部刮干净",
        "       便宜",
        "    2. 白色",
        "       要先刷一层底漆，晾干之后再刷两遍白漆，天",
        "       气潮湿的时候要多等两天才能继续",
        "    3. Red paint left from the last spring needs",
        "       two coats",
        "       Cheap",
        "",
        " enter to select · esc to cancel",
    ]);
    let layout = layout(&shown);
    let asked = "棚子和新铺的小路今年春天要刷成什么颜色，需要先把旧的漆皮全部刮干净再刷两遍吗？";
    assert_eq!(Some(&question(asked)), layout.parts.last());
    let sorted: Vec<(&str, Option<&str>)> = layout
        .choices
        .iter()
        .map(|it| (it.label.as_str(), it.detail.as_deref()))
        .collect();
    let red = "红色油漆去年春天剩下的可以刷两遍但是需要先把旧的漆皮全部刮干净";
    let white = "要先刷一层底漆，晾干之后再刷两遍白漆，天气潮湿的时候要多等两天才能继续";
    let english = "Red paint left from the last spring needs two coats";
    assert_eq!(
        vec![
            (red, Some("便宜")),
            ("白色", Some(white)),
            (english, Some("Cheap"))
        ],
        sorted
    );
}

/// Arrows lead to a choice without a digit, and in a low window some of those on
/// the way are out of sight: it gets no button.
#[test]
fn a_choice_the_arrows_can_not_be_counted_to_is_words() {
    let shown = screen(&[
        &"─".repeat(50),
        " Which jobs should the shed get?",
        " ❯ 1. [ ] Red paint",
        "          Two coats",
        "   2. [ ] White paint",
        " ↓ 3. [ ] Wood stain",
        "      Submit",
        " +2 more options",
        " space to toggle · esc to cancel",
    ]);
    let layout = layout(&shown);
    assert_eq!(
        strings(&["Red paint", "White paint", "Wood stain"]),
        labels(&layout)
    );
    let words = "Submit\n+2 more options\nspace to toggle · esc to cancel";
    assert_eq!(Some(words), layout.footer.as_deref());
}

/// In a low window the first and last choice in sight have a mark where the list
/// goes on, and so has a dashed line. They are picked as the others are.
#[test]
fn a_choice_with_a_scroll_mark_is_one() {
    let rule = "─".repeat(50);
    let asked = |rows: &[&str]| {
        let head = [rule.as_str(), " Which finish for the boards?", ""];
        let keys = ["", " enter to select · esc to cancel"];
        screen(&[&head, rows, &keys].concat())
    };
    let shown = asked(&[
        " ❯ 1. Oil",
        "      Soaks in",
        "   2. Wax",
        " ↓ 3. Wood stain",
        "      Keeps the grain",
    ]);
    let layout = layout(&shown);
    assert_eq!(strings(&["Oil", "Wax", "Wood stain"]), labels(&layout));
    let marked: Vec<bool> = layout.choices.iter().map(|it| it.marked).collect();
    assert_eq!(vec![true, false, false], marked);
    let shown = asked(&[" ↑ 2. Wax", " ❯ 3. Wood stain", " ↓ 4. Paint"]);
    let dialog = AgentScreenText::dialog(&shown, 60);
    assert_eq!(
        strings(&["2", "3", "4"]),
        AgentScreenText::choice_keys(&dialog)
    );
    let dashed = format!("{} ↓", "╌".repeat(41));
    assert!(AgentScreenText::is_separator_line(&dashed));
}

#[test]
fn every_line_of_the_dialog_lands_in_the_layout() {
    let (rule, dashes) = (rule(), dashes());
    // Nothing the terminal shows is dropped: each word is in a part, a choice
    // or the footer.
    let text_ = screen(&[
        &rule,
        " Bash command",
        " Create build.log and print ok",
        "",
        &dashes,
        " touch build.log && echo ok",
        &dashes,
        "",
        " Do you want to proceed?",
        " ❯ 1. Yes",
        "   2. Yes, and switch to auto mode · auto mode handles these prompts for you",
        "   3. No, and tell Claude what to do differently (esc)",
        "",
        " Esc to cancel · Tab to amend",
    ]);
    assert_every_word_lands(&text_);
}

// ---- Older versions' layouts ----

/// The stand-in `claude` of the agent fixture draws the dialogs of Claude
/// Code versions before 2.1.33x (the App Store frame is taken from it): a
/// diff without dashed lines around it, one dashed line under a long diff,
/// and a gutter (│) down a command and a question.
fn old_rule() -> String {
    "─".repeat(72)
}

#[test]
fn an_older_edit_without_dashed_lines_sorts_its_title_diff_and_question() {
    let old_rule = old_rule();
    let edit = screen(&[
        "⏺ Update(Sources/Map/TileCache.swift)",
        "",
        &old_rule,
        " Edit file",
        " Sources/Map/TileCache.swift",
        "  12 -  let capacity = 200 * MB",
        "  12 +  let capacity = 500 * MB",
        " Do you want to make this edit to TileCache.swift?",
        " ❯ 1. Yes",
        "   2. Yes, allow all edits during this session (shift+tab)",
        "   3. No, and tell Claude what to do differently (esc)",
        "",
        " Enter to confirm · Esc to cancel",
    ]);
    let layout = layout(&edit);
    assert_eq!(
        vec![
            title("Edit file", None),
            text("Sources/Map/TileCache.swift"),
            code(vec![
                removed("12 -  let capacity = 200 * MB"),
                added("12 +  let capacity = 500 * MB")
            ]),
            question("Do you want to make this edit to TileCache.swift?"),
        ],
        layout.parts
    );
    assert_eq!(
        strings(&[
            "Yes",
            "Yes, allow all edits during this session",
            "No, and tell Claude what to do differently"
        ]),
        labels(&layout)
    );
    assert_eq!(
        vec![None, Some("shift+tab".to_string()), Some("esc".to_string())],
        layout
            .choices
            .iter()
            .map(|it| it.hint.clone())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        Some("Enter to confirm · Esc to cancel".to_string()),
        layout.footer
    );
    assert_every_word_lands(&edit);

    let create = screen(&[
        &old_rule,
        " Create file",
        " hello.txt",
        "  1 hi",
        " Do you want to create hello.txt?",
        " ❯ 1. Yes",
        "   2. Yes, and switch to accept edits for this session",
        "   3. No",
        "",
        " Enter to confirm · Esc to cancel",
    ]);
    assert_eq!(
        vec![
            title("Create file", None),
            text("hello.txt"),
            code(vec![plain("1 hi")]),
            question("Do you want to create hello.txt?"),
        ],
        self::layout(&create).parts
    );
    assert_every_word_lands(&create);
}

#[test]
fn an_older_long_diff_with_one_dashed_line_keeps_its_title_out_of_the_code() {
    let old_rule = old_rule();
    let text_ = screen(&[
        &old_rule,
        " Overwrite file",
        " src/theme/tokens.ts",
        "  29 +  export const surface29 = { light: \"#f4f1ea\" };",
        "  30 +  export const surface30 = { light: \"#f4f1ea\" };",
        " ╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌",
        " Do you want to overwrite tokens.ts?",
        " ❯ 1. Yes",
        "   2. Yes, and switch to accept edits for this session (shift+tab)",
        "   3. No",
        "",
        " Esc to cancel · Tab to amend",
    ]);
    assert_eq!(
        vec![
            title("Overwrite file", None),
            text("src/theme/tokens.ts"),
            code(vec![
                added("29 +  export const surface29 = { light: \"#f4f1ea\" };"),
                added("30 +  export const surface30 = { light: \"#f4f1ea\" };"),
            ]),
            question("Do you want to overwrite tokens.ts?"),
        ],
        layout(&text_).parts
    );
    assert_every_word_lands(&text_);
}

#[test]
fn an_older_tall_command_keeps_its_description_apart_from_its_warning() {
    // Its rule and title scrolled off; the gutter marks where the command ends.
    let text_ = screen(&[
        "   │ shot(\"frame-29\", wait=1.0)   # walk step 29 of 30",
        "   │ shot(\"frame-30\", wait=1.0)   # walk step 30 of 30",
        "   │ EOF",
        "   │ rm -f $D/*.png $D/*.mp4",
        "   Clear the old shots and take new ones",
        " ╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌",
        "   Dangerous rm operation on possibly-empty variable path: $D/*.png in",
        "   `rm -f $D/*.png $D/*.mp4` (rewrite it as \"${D:?}\"/*.png or use a",
        "   literal path)",
        "",
        " Do you want to proceed?",
        " ❯ 1. Yes",
        "   2. No",
        "",
        " Esc to cancel · Tab to amend · ctrl+x ctrl+k twice to stop background …",
    ]);
    assert_eq!(
        vec![
            code(vec![
                plain("shot(\"frame-29\", wait=1.0)   # walk step 29 of 30"),
                plain("shot(\"frame-30\", wait=1.0)   # walk step 30 of 30"),
                plain("EOF"),
                plain("rm -f $D/*.png $D/*.mp4"),
            ]),
            text("Clear the old shots and take new ones"),
            text(
                &("Dangerous rm operation on possibly-empty variable path: $D/*.png in `rm -f $D/*.png $D/*.mp4` "
                    .to_string()
                    + "(rewrite it as \"${D:?}\"/*.png or use a literal path)")
            ),
            question("Do you want to proceed?"),
        ],
        layout(&text_).parts
    );
    assert_every_word_lands(&text_);
}

#[test]
fn a_scrolled_command_without_a_gutter_is_all_code() {
    let dashes = dashes();
    // Today's versions draw no gutter: with the top gone, a line that
    // starts with a digit is still the command's.
    let text_ = screen(&[
        "  print(sum(range(10)))",
        "  10 * 2",
        "  EOF",
        &dashes,
        "",
        " Do you want to proceed?",
        " ❯ 1. Yes",
        "   2. No",
    ]);
    assert_eq!(
        vec![
            code(vec![
                plain("print(sum(range(10)))"),
                plain("10 * 2"),
                plain("EOF")
            ]),
            question("Do you want to proceed?"),
        ],
        layout(&text_).parts
    );
}

#[test]
fn an_older_question_behind_a_gutter_is_the_question() {
    let old_rule = old_rule();
    let text_ = screen(&[
        &old_rule,
        " ☐ Logo source",
        "",
        "│ Where should the rows get their logos? (Every option keeps",
        "│ today's generic icons as the fallback.)",
        "",
        "❯ 1. Server first, then web (Recommended)",
        "     Read from the server; if missing, download and cache it.",
        "  2. Only from the server",
        "     Use a logo only if that server has one, never go online.",
        "  3. Type something.",
        &old_rule,
        "  4. Chat about this",
        "",
        "Enter to select · ↑/↓ to navigate · Esc to cancel",
    ]);
    let layout = layout(&text_);
    assert_eq!(
        vec![
            tabs("☐ Logo source"),
            question(
                "Where should the rows get their logos? (Every option keeps today's generic icons as the fallback.)"
            ),
        ],
        layout.parts
    );
    assert_eq!(
        vec![false, false, false, true],
        layout
            .choices
            .iter()
            .map(|it| it.set_apart)
            .collect::<Vec<_>>()
    );
    assert_every_word_lands(&text_);
}

/// Nothing the terminal shows is dropped: each word is in a part, a choice
/// or the footer. The marker, the gutter and choice numbers are drawn by the
/// card itself.
fn assert_every_word_lands(text: &str) {
    let layout = layout(text);
    let mut shown: Vec<String> = Vec::new();
    for part in &layout.parts {
        match part {
            AgentDialogLayoutPart::Tabs { text }
            | AgentDialogLayoutPart::Text { text }
            | AgentDialogLayoutPart::Question { text } => shown.push(text.clone()),
            AgentDialogLayoutPart::Title { text, note } => {
                shown.push(text.clone());
                shown.push(note.clone().unwrap_or_default());
            }
            AgentDialogLayoutPart::Code { lines } => {
                shown.extend(lines.iter().map(|line| line.text().to_string()))
            }
        }
    }
    for choice in &layout.choices {
        shown.extend([
            choice.key.clone().unwrap_or_default(),
            choice.label.clone(),
            choice.note.clone().unwrap_or_default(),
            choice.hint.clone().unwrap_or_default(),
            choice.detail.clone().unwrap_or_default(),
        ]);
    }
    shown.push(layout.footer.clone().unwrap_or_default());
    // `\s` is ASCII whitespace here.
    let joined = shown.join(" ");
    let words: std::collections::HashSet<&str> = Regex::new(r"[ \t\n\x0B\x0C\r()]+")
        .unwrap()
        .split(&joined)
        .filter(|it| !it.is_empty())
        .collect();
    let dialog = AgentScreenText::dialog(text, 40);
    let wanted: Vec<&str> = Regex::new(r"[ \t\n\x0B\x0C\r()❯│]+")
        .unwrap()
        .split(&dialog)
        .filter(|it| !it.is_empty())
        .filter(|it| !it.ends_with('.') || it[..it.len() - 1].parse::<i32>().is_err())
        .collect();
    for word in wanted {
        assert!(words.contains(word), "{word} is missing");
    }
}
