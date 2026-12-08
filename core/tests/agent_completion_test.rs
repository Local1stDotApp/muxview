// Port of AgentCompletionTest.kt: the samples in spec/completion/cases.json,
// which iOS runs too, and the generated lists.

use muxview_core::kt;
use muxview_core::prelude::*;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

const SPEC: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../spec/completion");

fn read_spec(name: &str) -> String {
    std::fs::read_to_string(format!("{SPEC}/{name}")).expect("spec/completion is next to core/")
}

fn cases() -> JsonVal {
    Json::parse(&read_spec("cases.json")).expect("cases.json parses")
}

/// `this[key]!!`.
fn at<'a>(value: &'a JsonVal, key: &str) -> &'a JsonVal {
    value
        .get(key)
        .unwrap_or_else(|| panic!("the sample has no {key}"))
}

fn strings(value: &JsonVal) -> Vec<String> {
    value.arr().iter().map(JsonVal::str).collect()
}

fn kind(name: &str) -> AgentKind {
    match name {
        "claude" => AgentKind::Claude,
        "codex" => AgentKind::Codex,
        "grok" => AgentKind::Grok,
        "agy" => AgentKind::Agy,
        _ => panic!("unknown agent {name}"),
    }
}

fn token(value: Option<&JsonVal>) -> Option<AgentCompletionToken> {
    let parts = value?.arr();
    if parts.is_empty() {
        return None;
    }
    let kind = if parts[0].str() == "command" {
        AgentCompletionKind::Command
    } else {
        AgentCompletionKind::File
    };
    Some(AgentCompletionToken {
        kind,
        start: parts[1].long() as i32,
        end: parts[2].long() as i32,
        query: parts[3].str(),
    })
}

fn source(tag: &str) -> AgentCommandSource {
    match tag {
        "user" => AgentCommandSource::User,
        "project" => AgentCommandSource::Project,
        "builtIn" => AgentCommandSource::BuiltIn,
        _ => AgentCommandSource::Plugin,
    }
}

fn tag(source: AgentCommandSource) -> String {
    match source {
        AgentCommandSource::User => "user",
        AgentCommandSource::Project => "project",
        AgentCommandSource::BuiltIn => "builtIn",
        AgentCommandSource::Plugin => "plugin",
    }
    .to_string()
}

fn home(kind: AgentKind, path: &str) -> AgentHome {
    AgentHome {
        kind,
        path: path.to_string(),
        binary_installed: true,
    }
}

/// A command as the samples write it: name, description, who added it, hint.
fn row(command: &AgentCommand) -> Vec<Option<String>> {
    vec![
        Some(command.name.clone()),
        Some(command.description.clone()),
        Some(
            command
                .plugin
                .clone()
                .unwrap_or_else(|| tag(command.source)),
        ),
        command.hint.clone(),
    ]
}

#[test]
fn tokens() {
    let cases = cases();
    for sample in at(&cases, "tokens").arr() {
        let text = at(sample, "text").str();
        let cursor = at(sample, "cursor").long() as i32;
        assert_eq!(
            token(sample.get("token")),
            AgentCompletion::token(&text, cursor),
            "{text} @ {cursor}"
        );
    }
}

#[test]
fn commands() {
    let cases = cases();
    for sample in at(&cases, "commands").arr() {
        let kind = kind(&at(sample, "agent").str());
        let custom: Vec<AgentCommand> = sample
            .get("custom")
            .map_or(&[][..], JsonVal::arr)
            .iter()
            .map(|row| {
                let r = row.arr();
                AgentCommand {
                    source: source(&r[2].str()),
                    ..AgentCommand::new(&r[0].str(), &r[1].str())
                }
            })
            .collect();
        let query = at(sample, "query").str();
        let items = AgentCompletion::command_items(
            &AgentCompletion::merged(kind, &custom),
            &query,
            kind,
            AgentCompletion::LIMIT,
        );
        let labels: Vec<String> = items.iter().map(|item| item.label.clone()).collect();
        let name = format!("{} /{query}", at(sample, "agent").str());
        if let Some(all) = sample.get("all") {
            assert_eq!(strings(all), labels, "{name}");
        }
        if let Some(first) = sample.get("first") {
            let wanted = strings(first);
            let got: Vec<String> = labels.iter().take(wanted.len()).cloned().collect();
            assert_eq!(wanted, got, "{name}");
        }
        if let Some(hints) = sample.get("hints") {
            for (label, hint) in hints.obj() {
                let item = items
                    .iter()
                    .find(|item| &item.label == label)
                    .unwrap_or_else(|| panic!("{name}: no {label}"));
                assert_eq!(Some(hint.str()), item.hint, "{name} {label}");
            }
        }
        for item in &items {
            assert!(
                item.insert.starts_with('/') && item.insert.ends_with(' '),
                "{name}"
            );
        }
    }
}

#[test]
fn files() {
    let cases = cases();
    let pairs = |value: &JsonVal| -> Vec<Vec<String>> { value.arr().iter().map(strings).collect() };
    for sample in at(&cases, "files").arr() {
        let kind = kind(&at(sample, "agent").str());
        let paths = strings(at(sample, "paths"));
        let query = at(sample, "query").str();
        let got: Vec<Vec<String>> =
            AgentCompletion::file_items(&paths, &query, kind, AgentCompletion::LIMIT)
                .into_iter()
                .map(|item| vec![item.label, item.insert])
                .collect();
        let name = format!("{} @{query}", at(sample, "agent").str());
        if let Some(all) = sample.get("all") {
            assert_eq!(pairs(all), got, "{name}");
        }
        if let Some(first) = sample.get("first") {
            let wanted = pairs(first);
            let head: Vec<Vec<String>> = got.iter().take(wanted.len()).cloned().collect();
            assert_eq!(wanted, head, "{name}");
        }
    }
}

#[test]
fn apply() {
    let cases = cases();
    for sample in at(&cases, "apply").arr() {
        let token = token(sample.get("token")).expect("a token");
        let insert = at(sample, "insert").str();
        let kind = if token.kind == AgentCompletionKind::Command {
            AgentCompletionItemKind::Command
        } else {
            AgentCompletionItemKind::File
        };
        let text = at(sample, "text").str();
        let edit = AgentCompletion::apply(
            &text,
            &token,
            &AgentCompletionItem::new(kt::trim(&insert), "", &insert, kind),
        );
        let wanted = AgentCompletionEdit {
            text: at(sample, "result").str(),
            cursor: at(sample, "cursor").long() as i32,
        };
        assert_eq!(wanted, edit, "{text}");
    }
}

#[test]
fn patterns() {
    let cases = cases();
    for pair in at(&cases, "patterns").arr() {
        let parts = strings(pair);
        let (query, pattern) = (&parts[0], &parts[1]);
        assert_eq!(*pattern, AgentFileSearch::pattern(query), "{query}");
    }
}

#[test]
fn narrowed() {
    let cases = cases();
    for sample in at(&cases, "narrowed").arr() {
        let name = at(sample, "name").str();
        let paths = strings(at(sample, "paths"));
        let want = at(sample, "narrowed");
        let want = if want.is_null() {
            None
        } else {
            Some(strings(want))
        };
        let got = AgentFileSearch::narrowed(
            &at(sample, "listedFor").str(),
            &paths,
            &at(sample, "query").str(),
        );
        assert_eq!(want, got, "{name}");
    }
    // A listing the server cut short may lack what the longer word wants.
    let listing: Vec<String> = (0..AgentFileSearch::MOST)
        .map(|it| format!("a{it}"))
        .collect();
    assert_eq!(None, AgentFileSearch::narrowed("a", &listing, "ab"));
}

#[test]
fn suggestions() {
    let cases = cases();
    for sample in at(&cases, "suggestions").arr() {
        let name = at(sample, "name").str();
        let input_box = ClaudeInputBox::parse(&strings(at(sample, "screen")).join("\n"));
        let suggestion = sample
            .get("suggestion")
            .filter(|it| !it.is_null())
            .map(JsonVal::str);
        assert_eq!(
            suggestion,
            input_box.as_ref().and_then(|it| it.suggestion.clone()),
            "{name}"
        );
        let text = sample.get("text").map(JsonVal::str).unwrap_or_default();
        assert_eq!(Some(text), input_box.map(|it| it.text), "{name}");
    }
}

#[test]
fn custom_commands() {
    let cases = cases();
    for sample in at(&cases, "customCommands").arr() {
        let home = home(kind(&at(sample, "agent").str()), &at(sample, "home").str());
        let cwd = sample.get("cwd").map(JsonVal::str);
        let output = strings(at(sample, "output")).join("\n");
        let got = AgentCommandFiles::parse(&output, &home, cwd.as_deref());
        let wanted = match sample.get("commands") {
            None | Some(JsonVal::Null) => {
                assert_eq!(None, got);
                continue;
            }
            Some(wanted) => wanted,
        };
        let rows: Vec<Vec<Option<String>>> = got.expect("a list").iter().map(row).collect();
        let expected: Vec<Vec<Option<String>>> = wanted
            .arr()
            .iter()
            .map(|r| {
                r.arr()
                    .iter()
                    .map(|v| if v.is_null() { None } else { Some(v.str()) })
                    .collect()
            })
            .collect();
        assert_eq!(expected, rows);
    }
}

/// The compiled lists are commands.json's (run spec/completion/generate.py).
#[test]
fn compiled_lists_match_the_json() {
    let json = Json::parse(&read_spec("commands.json")).expect("commands.json parses");
    for (name, kind) in [
        ("claude", AgentKind::Claude),
        ("codex", AgentKind::Codex),
        ("grok", AgentKind::Grok),
        ("agy", AgentKind::Agy),
    ] {
        let wanted: Vec<AgentCommand> = at(at(&json, name), "commands")
            .arr()
            .iter()
            .map(|c| AgentCommand {
                hint: c.get("hint").map(JsonVal::str),
                aliases: c.get("aliases").map(strings).unwrap_or_default(),
                ..AgentCommand::new(&at(c, "name").str(), &at(c, "description").str())
            })
            .collect();
        assert_eq!(wanted, AgentCompletion::built_in(kind), "{name}");
    }
}

#[test]
fn custom_commands_reach_every_root() {
    let paths = |roots: Vec<AgentCommandFilesRoot>| -> Vec<String> {
        roots.into_iter().map(|root| root.path).collect()
    };
    let claude = paths(AgentCommandFiles::roots(
        &home(AgentKind::Claude, "/home/dev/.claude"),
        Some("/home/dev/code/atlas"),
    ));
    assert_eq!(
        vec![
            "/home/dev/code/atlas/.claude/commands",
            "/home/dev/code/atlas/.claude/skills",
            "/home/dev/.claude/commands",
            "/home/dev/.claude/skills",
        ],
        claude
    );
    let grok = paths(AgentCommandFiles::roots(
        &home(AgentKind::Grok, "/home/dev/.grok"),
        None,
    ));
    assert_eq!(
        vec![
            "/home/dev/.grok/commands",
            "/home/dev/.grok/skills",
            "/home/dev/.claude/commands",
            "/home/dev/.claude/skills",
            "/home/dev/.agents/skills",
        ],
        grok
    );
    assert_eq!(
        None,
        AgentCommandFiles::list_command(
            &home(AgentKind::Codex, "/home/dev/.codex"),
            Some("/home/dev/code")
        )
    );
    // A session in the home folder reads the person's files as theirs.
    let nested = AgentCommandFiles::roots(
        &home(AgentKind::Claude, "/home/dev/.claude"),
        Some("/home/dev"),
    );
    assert_eq!(
        vec![AgentCommandSource::User, AgentCommandSource::User],
        nested.iter().map(|root| root.source).collect::<Vec<_>>()
    );
}

fn assert_near(expected: f64, actual: Option<f64>) {
    let actual = actual.expect("a score");
    assert!((expected - actual).abs() <= 1e-9, "{expected} != {actual}");
}

#[test]
fn near_score_follows_the_fuzzy_search() {
    assert_near(0.0, AgentCompletion::near_score("mod", "model"));
    assert_near(0.05, AgentCompletion::near_score("rev", "ultrareview"));
    assert_near(0.2, AgentCompletion::near_score("stats", "status"));
    assert_eq!(None, AgentCompletion::near_score("mdl", "model"));
    assert_eq!(None, AgentCompletion::near_score("xyz", "model"));
}

#[test]
fn file_search_parses_to_the_end_marker() {
    assert_eq!(
        Some(vec!["a.md".to_string(), "src/b.ts".to_string()]),
        AgentFileSearch::parse("a.md\nsrc/b.ts\nxf-done\n")
    );
    assert_eq!(None, AgentFileSearch::parse("a.md\n"));
}

/// The scripts are the same on iOS (cases.json holds what both print).
#[test]
fn scripts_match_the_samples() {
    let cases = cases();
    let scripts = at(&cases, "scripts");
    for sample in at(scripts, "fileSearch").arr() {
        assert_eq!(
            at(sample, "command").str(),
            AgentFileSearch::command(&at(sample, "cwd").str(), &at(sample, "query").str())
        );
    }
    for sample in at(scripts, "commandFiles").arr() {
        let home = home(kind(&at(sample, "agent").str()), &at(sample, "home").str());
        let cwd = sample.get("cwd").map(JsonVal::str);
        assert_eq!(
            Some(at(sample, "command").str()),
            AgentCommandFiles::list_command(&home, cwd.as_deref())
        );
    }
}

// ---- The scripts, run here by /bin/sh on made-up folders ----

fn sh(command: &str) -> String {
    let output = Command::new("/bin/sh")
        .arg("-c")
        .arg(command)
        .output()
        .expect("/bin/sh runs");
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn write(file: &Path, text: &str) {
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent).expect("a folder");
    }
    std::fs::write(file, text).expect("a file");
}

/// Kotlin's `createTempDirectory(prefix)`, removed again when it goes out of
/// scope, as the tests' `finally` blocks remove theirs.
struct TempDir(PathBuf);

impl TempDir {
    fn new(prefix: &str) -> TempDir {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "{prefix}{}-{}-{}",
            std::process::id(),
            kt::now_millis(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).expect("a temporary folder");
        TempDir(dir)
    }

    fn path(&self) -> String {
        self.0.to_string_lossy().into_owned()
    }

    fn file(&self, relative: &str) -> PathBuf {
        self.0.join(relative)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn file_search_runs_in_a_folder() {
    let dir = TempDir::new("muxview-files");
    write(&dir.file("src/components/Button.tsx"), "x");
    write(&dir.file("src/main.ts"), "x");
    write(&dir.file("README.md"), "x");
    write(&dir.file(".hidden/notes.md"), "x");
    write(&dir.file("it's here.txt"), "x");
    let top =
        AgentFileSearch::parse(&sh(&AgentFileSearch::command(&dir.path(), ""))).expect("a list");
    assert_eq!(
        [".hidden/", "README.md", "it's here.txt", "src/"]
            .map(String::from)
            .into_iter()
            .collect::<HashSet<_>>(),
        top.into_iter().collect::<HashSet<_>>()
    );
    let found =
        AgentFileSearch::parse(&sh(&AgentFileSearch::command(&dir.path(), "btn"))).expect("a list");
    assert_eq!(vec!["src/components/Button.tsx"], found);
    assert_eq!(
        Some(vec!["it's here.txt".to_string()]),
        AgentFileSearch::parse(&sh(&AgentFileSearch::command(&dir.path(), "t's")))
    );
    let listed = AgentFileSearch::parse(&sh(&AgentFileSearch::command(&dir.path(), "src/")))
        .expect("a list");
    let items =
        AgentCompletion::file_items(&listed, "src/", AgentKind::Claude, AgentCompletion::LIMIT);
    assert_eq!(
        vec![
            "src/components/",
            "src/main.ts",
            "src/components/Button.tsx"
        ],
        items
            .iter()
            .map(|item| item.label.as_str())
            .collect::<Vec<_>>()
    );
    // A folder that is gone lists nothing, and still ends.
    assert_eq!(
        Some(Vec::<String>::new()),
        AgentFileSearch::parse(&sh(&AgentFileSearch::command(
            &format!("{}/gone", dir.path()),
            "a"
        )))
    );
}

#[test]
fn file_search_keeps_to_gits_list() {
    if kt::is_blank(&sh("command -v git")) {
        return;
    }
    let dir = TempDir::new("muxview-git");
    write(&dir.file(".gitignore"), "build/\n");
    write(&dir.file("build/out.js"), "x");
    write(&dir.file("lib/tool.js"), "x");
    sh(&format!(
        "cd '{}' && git init -q . && git add lib/tool.js .gitignore",
        dir.path()
    ));
    write(&dir.file("lib/new.js"), "x");
    let found =
        AgentFileSearch::parse(&sh(&AgentFileSearch::command(&dir.path(), "js"))).expect("a list");
    assert_eq!(
        ["lib/tool.js", "lib/new.js"]
            .map(String::from)
            .into_iter()
            .collect::<HashSet<_>>(),
        found.into_iter().collect::<HashSet<_>>()
    );
}

#[test]
fn command_files_run_in_a_home() {
    let root = TempDir::new("muxview-home");
    let home = root.file(".claude");
    let project = root.file("code/atlas");
    write(
        &project.join(".claude/commands/deploy.md"),
        "---\ndescription: Deploy the site\nargument-hint: [env]\n---\n\nDeploy to $1\n",
    );
    write(
        &home.join("commands/frontend/component.md"),
        "---\ndescription: Make a component\n---\nMake it.\n",
    );
    write(
        &home.join("commands/plain.md"),
        "# Explain the build\n\nMore words.\n",
    );
    write(
        &home.join("skills/notes-helper/SKILL.md"),
        "---\nname: notes-helper\ndescription: Keep notes tidy\n---\nBody\n",
    );
    write(
        &home.join("skills/hidden/SKILL.md"),
        "---\nname: hidden\ndescription: Only for the model\nuser-invocable: false\n---\nBody\n",
    );
    write(
        &home.join("skills/synced/acct/shared/SKILL.md"),
        "---\nname: shared\ndescription: From the account\n---\n",
    );
    let plugin = home.join("plugins/cache/demo-market/tiles/1.0.0");
    write(
        &plugin.join("skills/tile-cache/SKILL.md"),
        "---\nname: tile-cache\ndescription: Tune the tile cache\n---\n",
    );
    write(
        &plugin.join("commands/tiles-help.md"),
        "---\ndescription: Tile help\n---\n",
    );
    let quiet = home.join("plugins/cache/demo-market/quiet/2.0.0");
    write(
        &quiet.join("commands/hush.md"),
        "---\ndescription: Should not show\n---\n",
    );
    write(
        &home.join("plugins/installed_plugins.json"),
        &(format!(
            "{{\n  \"version\": 2,\n  \"plugins\": {{\n    \"tiles@demo-market\": [\n      {{\n        \"scope\": \"user\",\n        \"installPath\": \"{}\"\n      }}\n    ],\n",
            plugin.display()
        ) + &format!(
            "    \"quiet@demo-market\": [\n      {{\n        \"installPath\": \"{}\"\n      }}\n    ]\n  }}\n}}\n",
            quiet.display()
        )),
    );
    write(
        &home.join("settings.json"),
        "{\n  \"enabledPlugins\": { \"tiles@demo-market\": true, \"quiet@demo-market\": false }\n}\n",
    );
    let agent = AgentHome {
        kind: AgentKind::Claude,
        path: home.to_string_lossy().into_owned(),
        binary_installed: true,
    };
    let project = project.to_string_lossy().into_owned();
    let command = AgentCommandFiles::list_command(&agent, Some(&project)).expect("a command");
    let listed = AgentCommandFiles::parse(&sh(&command), &agent, Some(&project)).expect("a list");
    let wanted = |name: &str, description: &str, tag: &str, hint: Option<&str>| {
        vec![
            Some(name.to_string()),
            Some(description.to_string()),
            Some(tag.to_string()),
            hint.map(String::from),
        ]
    };
    assert_eq!(
        vec![
            wanted("deploy", "Deploy the site", "project", Some("[env]")),
            wanted("frontend:component", "Make a component", "user", None),
            wanted("plain", "Explain the build", "user", None),
            wanted("notes-helper", "Keep notes tidy", "user", None),
            wanted("shared", "From the account", "user", None),
            wanted("tiles:tiles-help", "Tile help", "tiles", None),
            wanted("tiles:tile-cache", "Tune the tile cache", "tiles", None),
        ],
        listed.iter().map(row).collect::<Vec<_>>()
    );
    let merged = AgentCompletion::merged(AgentKind::Claude, &listed);
    let first = |query: &str| {
        AgentCompletion::command_items(&merged, query, AgentKind::Claude, AgentCompletion::LIMIT)
            .into_iter()
            .next()
            .expect("a command")
    };
    assert_eq!("/deploy", first("dep").label);
    assert_eq!(Some("project".to_string()), first("dep").tag);
}
