// Port of AgentPermissionsTest.kt in android/agent-core/src/test/kotlin/app/local1st/muxview/agent,
// itself a port of `apple/Tests/MuxviewCoreTests/AgentPermissionsTests.swift`.

use muxview_core::*;

const SETTINGS: &str = r#"{
  "model": "opus",
  "permissions": {
    "defaultMode": "default",
    "allow": ["Bash(swift test:*)", "Bash(git log:*)"],
    "deny": ["Read(./.env)"],
    "additionalDirectories": ["../shared"]
  },
  "hooks": {"SessionStart": [{"hooks": [{"type": "command", "command": "bash '/home/dev/.claude/hooks/herdr-agent-state.sh' session"}]}]}
}"#;

fn settings() -> &'static [u8] {
    SETTINGS.as_bytes()
}

fn text(data: &[u8]) -> String {
    String::from_utf8(data.to_vec()).expect("the writer writes UTF-8")
}

fn strings(value: Option<&JsonVal>) -> Option<Vec<String>> {
    value.map(|value| value.arr().iter().map(JsonVal::str).collect())
}

fn modes(list: &[Option<&str>]) -> Vec<Option<String>> {
    list.iter().map(|mode| mode.map(str::to_string)).collect()
}

fn owned(list: &[&str]) -> Vec<String> {
    list.iter().map(|rule| rule.to_string()).collect()
}

#[test]
fn reads_mode_and_rules() {
    let permissions = AgentPermissions::from_settings(settings()).unwrap();
    assert_eq!(Some("default"), permissions.mode.as_deref());
    assert_eq!(
        owned(&["Bash(swift test:*)", "Bash(git log:*)"]),
        permissions.allow
    );
    assert_eq!(owned(&["Read(./.env)"]), permissions.deny);
    assert_eq!(
        modes(&[
            None,
            Some("default"),
            Some("acceptEdits"),
            Some("plan"),
            Some("auto")
        ]),
        permissions.offered_modes()
    );
    assert_eq!(Some("default"), permissions.selected_mode());
}

#[test]
fn saving_keeps_everything_the_form_does_not_show() {
    let mut permissions = AgentPermissions::from_settings(settings()).unwrap();
    let mut allow = permissions.allow.clone();
    allow.push("Bash(npm run lint)".to_string());
    permissions = AgentPermissions {
        mode: Some("acceptEdits".to_string()),
        allow,
        deny: Vec::new(),
    };
    let saved = permissions.applying(settings()).unwrap();
    let root = Json::parse(&text(&saved)).unwrap();
    assert_eq!(Some("opus"), root.get("model").and_then(JsonVal::as_str));
    assert!(
        root.get("hooks").is_some(),
        "The Herdr hook lives in the same file"
    );
    let block = root.get("permissions").unwrap();
    assert!(block.as_obj().is_some());
    assert_eq!(
        Some("acceptEdits"),
        block.get("defaultMode").and_then(JsonVal::as_str)
    );
    assert_eq!(
        Some(owned(&[
            "Bash(swift test:*)",
            "Bash(git log:*)",
            "Bash(npm run lint)"
        ])),
        strings(block.get("allow"))
    );
    assert!(block.get("deny").is_none(), "An empty list is left out");
    assert_eq!(
        Some(owned(&["../shared"])),
        strings(block.get("additionalDirectories"))
    );
    assert_eq!(
        permissions,
        AgentPermissions::from_settings(&saved).unwrap()
    );
    assert_eq!(
        saved,
        permissions.applying(&saved).unwrap(),
        "Saving again changes nothing"
    );
    assert!(
        text(&saved).contains("bash '/home/dev/.claude/hooks"),
        "Slashes stay readable"
    );
    let text = text(&saved);
    assert!(text.contains("\"defaultMode\": \"acceptEdits\""), "{text}");
    assert!(!text.contains("\" : "), "Keys are written the usual way");
    // A value that happens to look like a separator is left alone. (The Swift checks
    // this on the helper that rewrites Foundation's `"key" : value`; the port writes
    // `"key": value` itself, so the same line goes through a save here.)
    assert_eq!(
        "{\n  \"a\": \"x\\\" : y\"\n}\n",
        self::text(
            &AgentPermissions::default()
                .applying("{\n  \"a\" : \"x\\\" : y\"\n}".as_bytes())
                .unwrap()
        )
    );
}

#[test]
fn an_empty_or_missing_file_is_an_empty_form() {
    let permissions = AgentPermissions::from_settings(&[]).unwrap();
    assert_eq!(AgentPermissions::default(), permissions);
    assert_eq!(
        None,
        permissions.selected_mode(),
        "Not set is its own row: Claude Code's default depends on its version"
    );
    assert_eq!("{\n\n}\n", text(&permissions.applying(b"\n").unwrap()));
    let one = AgentPermissions {
        deny: owned(&["Read(./.env)"]),
        ..permissions.clone()
    };
    let saved = one.applying(&[]).unwrap();
    assert_eq!(
        owned(&["Read(./.env)"]),
        AgentPermissions::from_settings(&saved).unwrap().deny
    );
}

#[test]
fn a_mode_the_form_does_not_know_is_kept_and_offered() {
    let file = br#"{"permissions":{"defaultMode":"dontAsk"}}"#;
    let permissions = AgentPermissions::from_settings(file).unwrap();
    assert_eq!(
        Some(&Some("dontAsk".to_string())),
        permissions.offered_modes().last()
    );
    assert_eq!(Some("dontAsk"), permissions.selected_mode());
    assert_eq!(
        Some("dontAsk".to_string()),
        AgentPermissions::from_settings(&permissions.applying(file).unwrap())
            .unwrap()
            .mode
    );
}

#[test]
fn manual_is_claude_codes_other_name_for_default() {
    let file = br#"{"permissions":{"defaultMode":"manual"}}"#;
    let permissions = AgentPermissions::from_settings(file).unwrap();
    assert_eq!(Some("default"), permissions.selected_mode());
    assert_eq!(
        modes(&[
            None,
            Some("default"),
            Some("acceptEdits"),
            Some("plan"),
            Some("auto")
        ]),
        permissions.offered_modes(),
        "No extra row for the alias"
    );
    let saved = text(&permissions.applying(file).unwrap());
    assert!(
        saved.contains("\"defaultMode\": \"manual\""),
        "Untouched, the file keeps its own spelling"
    );
}

#[test]
fn choosing_not_set_removes_the_key() {
    let permissions = AgentPermissions {
        mode: None,
        ..AgentPermissions::from_settings(settings()).unwrap()
    };
    let root = Json::parse(&text(&permissions.applying(settings()).unwrap())).unwrap();
    assert!(root.get("permissions").is_some());
    assert!(
        root.get("permissions")
            .and_then(|block| block.get("defaultMode"))
            .is_none()
    );
}

#[test]
fn broken_json_throws_instead_of_overwriting() {
    assert!(
        AgentPermissions::from_settings(b"{ not json")
            .unwrap_err()
            .is_io()
    );
    let not_an_object = AgentPermissions::default().applying(b"[1, 2]").unwrap_err();
    assert!(not_an_object.is_io());
    assert_eq!(
        "settings.json is not a JSON object",
        not_an_object.message()
    );
}

#[test]
fn rules_are_trimmed_and_not_repeated() {
    assert_eq!(
        Some("Bash(ls)".to_string()),
        AgentPermissions::cleaned("  Bash(ls)  \n", &[])
    );
    assert_eq!(
        None,
        AgentPermissions::cleaned("Bash(ls)", &owned(&["Bash(ls)"]))
    );
    assert_eq!(None, AgentPermissions::cleaned("   ", &[]));
}

// Kotlin only: the reader and writer that stand in for Foundation's JSONSerialization.
// Every expected text below is what the Swift original writes for the same file.

fn resaved(file: &str) -> String {
    text(
        &AgentPermissions::from_settings(file.as_bytes())
            .unwrap()
            .applying(file.as_bytes())
            .unwrap(),
    )
}

#[test]
fn a_saved_file_is_laid_out_as_on_ios() {
    let permissions = AgentPermissions {
        mode: Some("acceptEdits".to_string()),
        allow: owned(&[
            "Bash(swift test:*)",
            "Bash(git log:*)",
            "Bash(npm run lint)",
        ]),
        deny: Vec::new(),
    };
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
  "model": "opus",
  "permissions": {
    "additionalDirectories": [
      "../shared"
    ],
    "allow": [
      "Bash(swift test:*)",
      "Bash(git log:*)",
      "Bash(npm run lint)"
    ],
    "defaultMode": "acceptEdits"
  }
}
"#;
    assert_eq!(expected, text(&permissions.applying(settings()).unwrap()));
}

#[test]
fn empty_objects_and_lists_keep_foundations_blank_line() {
    assert_eq!(
        [
            "{",
            "  \"a\": {",
            "",
            "  },",
            "  \"b\": [",
            "",
            "  ],",
            "  \"c\": {",
            "    \"d\": {",
            "",
            "    },",
            "    \"e\": [",
            "",
            "    ]",
            "  },",
            "  \"f\": [",
            "    [",
            "",
            "    ],",
            "    {",
            "",
            "    }",
            "  ]",
            "}",
            "",
        ]
        .join("\n"),
        resaved(r#"{"a":{},"b":[],"c":{"d":{},"e":[]},"f":[[],{}]}"#)
    );
    // The form's own empty lists and an emptied block are left out instead.
    assert_eq!(
        "{\n  \"permissions\": {\n    \"other\": {\n\n    }\n  }\n}\n",
        resaved(r#"{"permissions":{"allow":[],"deny":[],"other":{}}}"#)
    );
    assert_eq!("{\n\n}\n", resaved(r#"{"permissions":{}}"#));
    assert_eq!(
        "{\n  \"a\": 1\n}\n",
        resaved(r#"{"permissions":"oops","a":1}"#)
    );
}

#[test]
fn keys_sort_as_foundation_sorts_them() {
    let file = r#"{"b":1,"A":2,"a":3,"B":4,"item10":1,"item2":2,"Item2":3,"z":0,"_x":1,"$schema":"s","Z":1,"aa":1,"AA":2,"a1":1,"a01":2,"a001":3,"10":1,"9":2,"a b":1,"a-b":1,"a_b":2,"aB":1,"ab":2,"Ab":3,"AB":4,"http_proxy":1,"HTTPS_PROXY":2,"HTTP_PROXY":4,"PATH":3,"PreToolUse":1,"PostToolUse":2,"a.b":1,"a/b":1,"":0}"#;
    let saved = resaved(file);
    let keys: Vec<&str> = saved
        .split('\n')
        .filter(|line| line.starts_with("  \""))
        .map(|line| &line[3..line.rfind("\": ").unwrap()])
        .collect();
    assert_eq!(
        vec![
            "",
            "_x",
            "$schema",
            "9",
            "10",
            "a",
            "A",
            "a b",
            "a_b",
            "a-b",
            "a.b",
            "a/b",
            "a1",
            "a01",
            "a001",
            "aa",
            "AA",
            "ab",
            "aB",
            "Ab",
            "AB",
            "b",
            "B",
            "http_proxy",
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "item2",
            "Item2",
            "item10",
            "PATH",
            "PostToolUse",
            "PreToolUse",
            "z",
            "Z",
        ],
        keys
    );
    // Nested objects are sorted the same way.
    let env = resaved(
        r#"{"env":{"HTTPS_PROXY":"x","HTTP_PROXY":"y","NO_PROXY":"z","no_proxy":"w","A1":"1","A_1":"2","A-1":"3"}}"#,
    );
    assert_eq!(
        vec![
            "A_1",
            "A-1",
            "A1",
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "no_proxy",
            "NO_PROXY"
        ],
        env.split('\n')
            .filter(|line| line.starts_with("    \""))
            .map(|line| &line[5..line.rfind("\": ").unwrap()])
            .collect::<Vec<_>>()
    );
}

#[test]
fn numbers_and_other_values_are_carried_through_as_written() {
    assert_eq!(
        [
            "{",
            "  \"a\": 10,",
            "  \"big\": 18446744073709551615,",
            "  \"c\": 1.5,",
            "  \"e\": 0,",
            "  \"e2\": 0.30000000000000004,",
            "  \"h\": 123456789.123456789,",
            "  \"m\": true,",
            "  \"n\": false,",
            "  \"neg\": -9223372036854775808,",
            "  \"o\": null,",
            "  \"p\": 100000000000000000000000,",
            "  \"q\": -7",
            "}",
            "",
        ]
        .join("\n"),
        resaved(
            r#"{"a":10,"c":1.5,"e":0,"m":true,"n":false,"o":null,"p":100000000000000000000000,"q":-7,"big":18446744073709551615,"neg":-9223372036854775808,"h":123456789.123456789,"e2":0.30000000000000004}"#
        )
    );
    // Foundation would respell these (0.10000000000000001, 100000, 10); the port leaves a number alone.
    assert_eq!(
        "{\n  \"a\": 0.1,\n  \"b\": 1e5,\n  \"c\": 10.0\n}\n",
        resaved(r#"{"a":0.1,"b":1e5,"c":10.0}"#)
    );
}

#[test]
fn text_is_escaped_as_foundation_escapes_it() {
    let file = "{\"a\":\"sl/ash \\/ q\\\" bs\\\\ nl\\n tab\\t cr\\r bs\\b ff\\f u1\\u0001 del\\u007f ls\\u2028 e\\u00e9 emoji\\ud83d\\ude00 raw😀 中 <>&' x1f\\u001f nul\\u0000\",\"k/ey\\n\":1}";
    assert_eq!(
        "{\n  \"a\": \"sl/ash / q\\\" bs\\\\ nl\\n tab\\t cr\\r bs\\b ff\\f u1\\u0001 del\u{7F} ls\u{2028} eé emoji😀 raw😀 中 <>&' x1f\\u001f nul\\u0000\",\n  \"k/ey\\n\": 1\n}\n",
        resaved(file)
    );
    let rule = "it's \"q\" \\ / é\n";
    let saved = AgentPermissions {
        deny: owned(&[rule]),
        ..AgentPermissions::default()
    }
    .applying(&[])
    .unwrap();
    assert_eq!(
        "{\n  \"permissions\": {\n    \"deny\": [\n      \"it's \\\"q\\\" \\\\ / é\\n\"\n    ]\n  }\n}\n",
        text(&saved)
    );
    assert_eq!(
        owned(&[rule]),
        AgentPermissions::from_settings(&saved).unwrap().deny
    );
}

#[test]
fn what_foundation_reads_is_read_the_same_way() {
    // The first of a repeated key wins.
    assert_eq!(
        "{\n  \"a\": 1,\n  \"b\": {\n    \"x\": 1\n  },\n  \"n\": null\n}\n",
        resaved(r#"{"a":1,"a":2,"b":{"x":1},"b":{"y":2},"n":null,"n":1}"#)
    );
    // One comma before a closing bracket passes.
    assert_eq!(
        "{\n  \"a\": [\n    1,\n    2\n  ]\n}\n",
        resaved(r#"{"a":[1,2,],}"#)
    );
    // A byte order mark is read and not written back.
    assert_eq!("{\n  \"a\": 1\n}\n", resaved("\u{FEFF}{\"a\":1}"));
    assert_eq!("{\n  \"a\": 1\n}\n", resaved(" \n\t{ \"a\" : 1 }\n "));
    assert_eq!("{\n\n}\n", resaved(" \t\r\n"));
    // Values of the wrong type are not rules.
    let odd = AgentPermissions::from_settings(
        br#"{"permissions":{"defaultMode":5,"allow":"x","deny":[1,"a",null,"b",["c"]]}}"#,
    )
    .unwrap();
    assert_eq!(
        AgentPermissions {
            mode: None,
            allow: Vec::new(),
            deny: owned(&["a", "b"])
        },
        odd
    );
}

#[test]
fn a_file_foundation_refuses_is_refused() {
    let broken = [
        r#"{"a":1} x"#,
        "{\"a\":\"x\ty\"}",
        r#"{"a":"\ud83d"}"#,
        r#"{"a":"\ude00"}"#,
        r#"{"a":"\ud83dA"}"#,
        r#"{"a":01}"#,
        r#"{"a":-01}"#,
        r#"{"a":1.}"#,
        r#"{"a":+1}"#,
        r#"{"a":.5}"#,
        r#"{"a":-}"#,
        r#"{"a":1e}"#,
        r#"{"a":True}"#,
        r#"{,}"#,
        r#"{"a":1,,}"#,
        r#"{"a":[,]}"#,
        r#"{,"a":1}"#,
        r#"{'a':1}"#,
        r#"{"a":1 /* c */}"#,
        "{\u{C}\"a\":1}",
        "{\u{A0}\"a\":1}",
        r#"{"a":"\U0041"}"#,
        r#"{a:1}"#,
        r#"{"a" 1}"#,
        r#"{"a":1 "b":2}"#,
        r#"{"a":[1 2]}"#,
        "{\"a\":1}\u{0}",
        r#"{"a":"x"#,
        r#"{"a":"#,
        r#"{"a":"\u12"}"#,
        r#"{"a":"\x"}"#,
        r#"{"a":tru}"#,
        r#"{"a":nulll}"#,
        r#"{"a":[1,2"#,
        r#"{"a":{"b":1}"#,
        "5",
        "\"s\"",
        "null",
        "[]",
        r#"[{"permissions":{}}]"#,
    ];
    for file in broken {
        assert!(
            AgentPermissions::from_settings(file.as_bytes())
                .unwrap_err()
                .is_io(),
            "{file}"
        );
        assert!(
            AgentPermissions::default()
                .applying(file.as_bytes())
                .unwrap_err()
                .is_io(),
            "{file}"
        );
    }
    // Bytes that are not UTF-8 must not come back as replacement characters.
    let not_utf8 = [0x7B, 0x22, 0x61, 0x22, 0x3A, 0x22, 0xFF, 0x22, 0x7D];
    assert!(
        AgentPermissions::default()
            .applying(&not_utf8)
            .unwrap_err()
            .is_io()
    );
}
