//! ConfigFileTest, the golden table of configs the Kotlin server read, and
//! the environment's names and defaults.

mod common;

use common::{fixture_json, temp_dir};
use muxview_core::json::Json;
use muxview_web::config::{ConfigError, ConfigFile, HostConfig, WebConfig};
use std::collections::HashMap;
use std::path::PathBuf;

fn message(text: &str) -> String {
    ConfigFile::parse(text).unwrap_err().0
}

#[test]
fn the_example_in_the_folder_is_a_valid_config() {
    let text = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("muxview.example.json"),
    )
    .unwrap();
    let hosts = ConfigFile::parse(&text).unwrap();
    assert_eq!(
        hosts
            .iter()
            .map(|host| host.id.as_str())
            .collect::<Vec<_>>(),
        ["desk", "lab"]
    );
    assert_eq!(hosts[1].port, 2222);
    assert!(!hosts[1].herdr);
}

#[test]
fn a_host_takes_its_defaults() {
    let hosts = ConfigFile::parse(
        r#"{"hosts": [{"id": "desk", "address": "192.0.2.10", "user": "sam", "privateKey": "/config/id_ed25519"}]}"#,
    )
    .unwrap();
    let mut expected = HostConfig::new("desk", "desk", "192.0.2.10", "sam");
    expected.private_key = Some("/config/id_ed25519".to_string());
    assert_eq!(hosts, [expected]);
    assert_eq!(hosts[0].port, 22);
    assert!(hosts[0].herdr);
}

#[test]
fn every_field_is_read() {
    let hosts = ConfigFile::parse(
        r#"{"hosts": [{"id": "lab", "name": "Lab box", "address": "lab.example.com", "port": 2222, "user": "dev",
           "password": "secret", "hostKey": "SHA256:abc", "herdr": false}]}"#,
    )
    .unwrap();
    let expected = HostConfig {
        id: "lab".to_string(),
        name: "Lab box".to_string(),
        address: "lab.example.com".to_string(),
        port: 2222,
        user: "dev".to_string(),
        private_key: None,
        passphrase: None,
        password: Some("secret".to_string()),
        host_key: Some("SHA256:abc".to_string()),
        herdr: false,
    };
    assert_eq!(hosts, [expected]);
}

#[test]
fn a_broken_file_says_what_is_wrong() {
    assert_eq!(message("[]"), "The config file is not a JSON object");
    assert_eq!(message("{}"), "The config file lists no \"hosts\"");
    assert_eq!(
        message(r#"{"hosts": [{"id": "a", "user": "u", "password": "p"}]}"#),
        "hosts[0] has no \"address\""
    );
    assert_eq!(
        message(r#"{"hosts": [{"id": "a", "address": "h", "user": "u"}]}"#),
        "hosts[0] needs a \"privateKey\" or a \"password\""
    );
    assert_eq!(
        message(r#"{"hosts": [{"id": "a/b", "address": "h", "user": "u", "password": "p"}]}"#),
        "hosts[0]: the id may hold only letters, digits, - and _"
    );
    assert_eq!(
        message(
            r#"{"hosts": [{"id": "a", "address": "h", "user": "u", "password": "p"}, {"id": "a", "address": "i", "user": "u", "password": "p"}]}"#
        ),
        "Host ids must differ: a"
    );
}

fn text(value: Option<&Json>) -> Option<String> {
    value.and_then(|value| value.as_str()).map(str::to_string)
}

/// Every config in `configs.json` gives the hosts written down with it, or the
/// message.
#[test]
fn the_golden_configs_read_as_written_down() {
    let rows = fixture_json("configs.json");
    assert!(rows.as_array().unwrap_or_default().len() > 70);
    for row in rows.as_array().unwrap_or_default() {
        let input = row.get("text").and_then(|t| t.as_str()).unwrap();
        let got = ConfigFile::parse(input);
        match row.get("error").and_then(|e| e.as_str()) {
            Some(error) => assert_eq!(got, Err(ConfigError(error.to_string())), "{input}"),
            None => {
                let hosts = got.unwrap_or_else(|e| panic!("{input}: {e}"));
                let expected = row.get("hosts").unwrap().as_array().unwrap_or_default();
                assert_eq!(hosts.len(), expected.len(), "{input}");
                for (host, want) in hosts.iter().zip(expected) {
                    let actual = HostConfig {
                        id: text(want.get("id")).unwrap(),
                        name: text(want.get("name")).unwrap(),
                        address: text(want.get("address")).unwrap(),
                        port: want.get("port").unwrap().to_i64().unwrap_or_default() as i32,
                        user: text(want.get("user")).unwrap(),
                        private_key: text(want.get("privateKey")),
                        passphrase: text(want.get("passphrase")),
                        password: text(want.get("password")),
                        host_key: text(want.get("hostKey")),
                        herdr: want.get("herdr").unwrap().as_bool().unwrap_or_default(),
                    };
                    assert_eq!(host, &actual, "{input}");
                }
            }
        }
    }
}

fn env(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

#[test]
fn the_environment_names_the_file_and_the_rest_has_defaults() {
    let dir = temp_dir("config");
    let file = dir.join("muxview.json");
    std::fs::write(
        &file,
        r#"{"hosts": [{"id": "desk", "address": "192.0.2.10", "user": "sam", "password": "x"}]}"#,
    )
    .unwrap();
    let path = file.to_string_lossy().into_owned();
    let config = WebConfig::from_env(&env(&[("MUXVIEW_CONFIG", &path)])).unwrap();
    assert_eq!(config.token, None);
    assert_eq!(config.bind, "0.0.0.0");
    assert_eq!(config.port, 8080);
    assert_eq!(config.data_dir, PathBuf::from("/data"));
    assert_eq!(config.hosts[0].id, "desk");

    let config = WebConfig::from_env(&env(&[
        ("MUXVIEW_CONFIG", &path),
        ("MUXVIEW_TOKEN", "  "),
        ("MUXVIEW_BIND", "127.0.0.1"),
        ("MUXVIEW_PORT", "not a port"),
        ("MUXVIEW_DATA", "/srv/muxview/"),
    ]))
    .unwrap();
    // A blank token is none, a port that isn't a number is the default.
    assert_eq!(config.token, None);
    assert_eq!(config.bind, "127.0.0.1");
    assert_eq!(config.port, 8080);
    assert_eq!(config.data_dir, PathBuf::from("/srv/muxview"));

    let config = WebConfig::from_env(&env(&[
        ("MUXVIEW_CONFIG", &path),
        ("MUXVIEW_TOKEN", "t0k"),
        ("MUXVIEW_PORT", "8211"),
    ]))
    .unwrap();
    assert_eq!(config.token.as_deref(), Some("t0k"));
    assert_eq!(config.port, 8211);
}

#[test]
fn a_missing_file_says_which_variable_names_it() {
    let missing =
        WebConfig::from_env(&env(&[("MUXVIEW_CONFIG", "/nowhere//muxview.json")])).unwrap_err();
    assert_eq!(
        missing.0,
        "No config file at /nowhere/muxview.json; set MUXVIEW_CONFIG"
    );
}
