//! The Kotlin server's `SwitchesTest`: what each agent offers to switch,
//! and how a picker's steps and a Bypass restart reach the page.

use std::collections::HashSet;

use muxview_core::json::{Json, JsonVal};
use muxview_core::{
    AgentKind, AgentLiveChoice, AgentLiveLook, AgentLiveStep, AgentStartOptions,
    CodexScreensPicker, CodexScreensPickerRow, HerdrAgent,
};
use muxview_web::switching::{Shown, Step, Switches};

fn texts(value: &JsonVal) -> Vec<String> {
    value.arr().iter().map(JsonVal::str).collect()
}

fn field<'a>(value: &'a JsonVal, key: &str) -> &'a JsonVal {
    value
        .get(key)
        .unwrap_or_else(|| panic!("no {key} in {value:?}"))
}

#[test]
fn each_agent_offers_what_its_own_keys_switch() {
    let claude = Switches::choices(AgentKind::Claude);
    assert_eq!(AgentStartOptions::MODES, texts(field(&claude, "modes")));
    assert_eq!(
        vec!["opus", "sonnet", "haiku", "fable"],
        texts(field(&claude, "models"))
    );
    assert_eq!(
        AgentStartOptions::CODEX_MODES,
        texts(field(&Switches::choices(AgentKind::Codex), "modes"))
    );
    // Shift+Tab's own order.
    assert_eq!(
        vec!["bypassPermissions", "default", "plan", "auto"],
        texts(field(&Switches::choices(AgentKind::Grok), "modes"))
    );
    assert_eq!(
        vec!["auto", "plan", "default", "acceptEdits"],
        texts(field(&Switches::choices(AgentKind::Agy), "modes"))
    );
}

fn look(mode: &str, model: &str, effort: &str) -> AgentLiveLook {
    AgentLiveLook {
        mode: mode.to_string(),
        model: model.to_string(),
        effort: Some(effort.to_string()),
    }
}

#[test]
#[ignore = "needs agent_live_switch"]
fn grok_says_which_switches_it_saves() {
    let read = look("bypassPermissions", "Grok 4.7", "high");
    let shown = Switches::look(AgentKind::Grok, Some(&read));
    let saves = field(&shown, "saves");
    let modes = field(saves, "modes");
    // Where it is now saves nothing; on the way to Plan it stops at Manual, which it saves.
    assert!(field(modes, "bypassPermissions").is_null());
    assert_eq!(Some("~/.grok/config.toml"), field(modes, "plan").as_str());
    assert_eq!(Some("~/.grok/config.toml"), field(saves, "picker").as_str());
}

#[test]
#[ignore = "needs agent_live_switch"]
fn the_antigravity_cli_saves_its_model_but_never_its_mode() {
    let read = look("auto", "Gemini 4 Hydrogen", "high");
    let shown = Switches::look(AgentKind::Agy, Some(&read));
    let saves = field(&shown, "saves");
    let modes: HashSet<bool> = field(saves, "modes")
        .obj()
        .values()
        .map(JsonVal::is_null)
        .collect();
    assert_eq!(HashSet::from([true]), modes);
    assert_eq!(
        Some("~/.gemini/antigravity-cli/settings.json"),
        field(saves, "picker").as_str()
    );
}

#[test]
fn a_codex_step_shows_its_rows_in_codexs_words() {
    let row = |number: i32, label: &str, detail: &str, current: bool| CodexScreensPickerRow {
        number,
        label: label.to_string(),
        detail: detail.to_string(),
        is_current: current,
        is_default: current,
    };
    let picker = CodexScreensPicker {
        title: "Select Reasoning Level for GPT-6-Luna".to_string(),
        rows: vec![
            row(1, "Low", "Fast responses", false),
            row(2, "Medium", "", true),
        ],
        cursor: Some(1),
        offers_session_only: true,
        enter_saves_default: true,
    };
    let shown = Shown {
        token: 7,
        step: Step::Codex(picker),
        titles: Vec::new(),
    };
    assert_eq!(
        concat!(
            r#"{"token":7,"title":"Select Reasoning Level for GPT-6-Luna","rows":["#,
            r#"{"label":"Low","detail":"Fast responses","marks":[]},"#,
            r#"{"label":"Medium","detail":null,"marks":["(current)","(default)"]}]}"#,
        ),
        Json::stringify(&Switches::step_json(&shown))
    );
}

#[test]
fn a_grok_step_marks_the_current_row_with_its_own_word() {
    let step = AgentLiveStep {
        choice: AgentLiveChoice::Effort,
        rows: vec!["Extra High".to_string(), "High".to_string()],
        current: Some(1),
        mark: "(active)".to_string(),
    };
    let shown = Shown {
        token: 3,
        step: Step::Live(step),
        titles: Vec::new(),
    };
    assert_eq!(
        concat!(
            r#"{"token":3,"choice":"effort","rows":[{"label":"Extra High","detail":null,"marks":[]},"#,
            r#"{"label":"High","detail":null,"marks":["(active)"]}]}"#,
        ),
        Json::stringify(&Switches::step_json(&shown))
    );
}

#[test]
#[ignore = "needs herdr_cli"]
fn bypass_restarts_the_session_with_the_effort_and_model_shown() {
    let body = Json::parse(r#"{"effort":"low","model":"opus","mode":"default"}"#).unwrap();
    let restart = Switches::bypass_restart("7a1c2e90-3b4d-4f6a-9c1e-2d3f4a5b6c01", Some(&body));
    assert_eq!(
        Some(
            "claude --dangerously-skip-permissions --model opus --effort low --resume 7a1c2e90-3b4d-4f6a-9c1e-2d3f4a5b6c01"
        ),
        field(&restart, "command").as_str()
    );
}

#[test]
fn a_restart_takes_only_bypass_and_the_effort_and_model_claude_lists() {
    let body = Json::parse(r#"{"effort":"--rm","model":"x; y"}"#).unwrap();
    assert_eq!(
        AgentStartOptions {
            mode: Some(AgentStartOptions::BYPASS_MODE.to_string()),
            effort: None,
            model: None,
        },
        Switches::restart_options(Some(&body))
    );
}

#[test]
fn a_restart_goes_on_the_session_the_address_or_the_agent_names() {
    let mut agent = HerdrAgent::new("w1:p2");
    agent.session_id = Some("9F8E7D6C-0000-4000-8000-000000000001".to_string());
    assert_eq!(
        Some("7a1c2e90-3b4d-4f6a-9c1e-2d3f4a5b6c01".to_string()),
        Switches::session_of("7A1C2E90-3B4D-4F6A-9C1E-2D3F4A5B6C01", &agent)
    );
    assert_eq!(
        Some("9f8e7d6c-0000-4000-8000-000000000001".to_string()),
        Switches::session_of("agent:default/w1:p2", &agent)
    );
    assert_eq!(
        None,
        Switches::session_of("agent:default/w1:p2", &HerdrAgent::new("w1:p2"))
    );
}
