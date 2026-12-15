//! The known_hosts file as the Kotlin server's `KnownHostsFile` (sshj's
//! `OpenSSHKnownHosts`) reads and writes it, replayed from golden files the
//! Kotlin classes wrote, and pinned fingerprints as sshj's
//! `FingerprintVerifier` reads them.

mod common;

use common::{fixture, fixture_json, key, temp_dir};
use muxview_web::host_keys::{Fingerprint, sha256_fingerprint};
use muxview_web::known_hosts::KnownHostsFile;

/// Hosts seen one after another, each with a fresh verifier as each
/// connection makes one: what the file says, whether the key passes, and
/// the file after each.
#[test]
fn hosts_are_trusted_on_first_sight_and_written_down_as_the_kotlin_server_writes_them() {
    let file = temp_dir("known").join("data").join("known_hosts");
    let known = KnownHostsFile::new(&file);
    let steps = fixture_json("known-hosts.json");
    assert_eq!(steps.as_array().unwrap_or_default().len(), 10);
    for step in steps.as_array().unwrap_or_default() {
        let host = step.get("host").unwrap().text();
        let port = step.get("port").unwrap().to_i64().unwrap_or_default() as i32;
        let name = step.get("key").unwrap().text();
        let verifier = known.verifier();
        let existing: Vec<String> = step
            .get("existing")
            .unwrap()
            .as_array()
            .unwrap_or_default()
            .iter()
            .map(|v| v.text())
            .collect();
        assert_eq!(
            verifier.existing_algorithms(&host, port),
            existing,
            "{host}:{port} {name}"
        );
        let accepted = known.verify(&verifier, &host, port, &key(&name)).unwrap();
        assert_eq!(
            accepted,
            step.get("accepted").unwrap().as_bool().unwrap_or_default(),
            "{host}:{port} {name}"
        );
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            step.get("file").unwrap().text(),
            "{host}:{port} {name}"
        );
    }
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        fixture("known_hosts")
    );
}

/// A file someone edited: comments, blank lines, tabs, markers, hashed and
/// wildcard hosts, a line sshj can't read. Each check starts from the file
/// as the one before left it.
#[test]
fn an_edited_file_is_read_and_rewritten_as_sshj_does() {
    let file = temp_dir("known-edited").join("known_hosts");
    std::fs::write(&file, fixture("known-hosts-edited-input")).unwrap();
    let checks = fixture_json("known-hosts-edited.json");
    assert_eq!(checks.as_array().unwrap_or_default().len(), 9);
    for check in checks.as_array().unwrap_or_default() {
        let host = check.get("host").unwrap().text();
        let port = check.get("port").unwrap().to_i64().unwrap_or_default() as i32;
        let name = check.get("key").unwrap().text();
        assert!(check.get("error").unwrap().is_null());
        let known = KnownHostsFile::new(&file);
        let verifier = known.verifier();
        let existing: Vec<String> = check
            .get("existing")
            .unwrap()
            .as_array()
            .unwrap_or_default()
            .iter()
            .map(|v| v.text())
            .collect();
        assert_eq!(
            verifier.existing_algorithms(&host, port),
            existing,
            "{host}:{port} {name}"
        );
        let accepted = known.verify(&verifier, &host, port, &key(&name)).unwrap();
        assert_eq!(
            accepted,
            check.get("accepted").unwrap().as_bool().unwrap_or_default(),
            "{host}:{port} {name}"
        );
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            check.get("file").unwrap().text(),
            "{host}:{port} {name}"
        );
    }
}

#[test]
fn a_hashed_host_matches_the_name_it_was_hashed_from() {
    // `ssh-keygen -H` hashes a name with HMAC-SHA1 under a random salt.
    let salt = [7u8; 20];
    let host = "hashed.example.test";
    use hmac::{KeyInit, Mac};
    let mut mac = hmac::Hmac::<sha1::Sha1>::new_from_slice(&salt).unwrap();
    mac.update(host.as_bytes());
    let hash = format!(
        "|1|{}|{}",
        muxview_web::host_keys::base64(&salt),
        muxview_web::host_keys::base64(&mac.finalize().into_bytes())
    );
    let ed = fixture("keys/ed25519.pub");
    let blob = ed.split(' ').nth(1).unwrap();
    let file = temp_dir("known-hashed").join("known_hosts");
    std::fs::write(
        &file,
        format!("{hash} ssh-ed25519 {blob}\n|1|onlythree ssh-ed25519 {blob}\n"),
    )
    .unwrap();
    let known = KnownHostsFile::new(&file);
    let verifier = known.verifier();
    assert_eq!(verifier.existing_algorithms(host, 22), ["ssh-ed25519"]);
    assert!(
        verifier
            .existing_algorithms("other.example.test", 22)
            .is_empty()
    );
    assert!(known.verify(&verifier, host, 22, &key("ed25519")).unwrap());
    assert!(!known.verify(&verifier, host, 22, &key("other")).unwrap());
}

#[test]
fn fingerprints_print_as_ssh_keygen_prints_them() {
    let prints = fixture_json("fingerprints-of-keys.json");
    for name in ["ed25519", "rsa", "p256", "p384", "p521", "other"] {
        assert_eq!(
            sha256_fingerprint(&key(name)),
            prints.get(name).unwrap().text(),
            "{name}"
        );
    }
}

/// Every fingerprint the golden harness pinned: accepted, refused, or failing
/// with the JVM's words, as with the Kotlin server.
#[test]
fn pinned_fingerprints_are_read_as_sshj_reads_them() {
    let ed = key("ed25519");
    let rows = fixture_json("fingerprint-verifier.json");
    assert_eq!(rows.as_array().unwrap_or_default().len(), 31);
    for row in rows.as_array().unwrap_or_default() {
        let input = row.get("input").unwrap().text();
        match Fingerprint::parse(&input) {
            Ok(fingerprint) => {
                assert!(row.get("error").unwrap().is_null(), "{input:?}");
                assert_eq!(
                    fingerprint.matches(&ed),
                    row.get("accepts").unwrap().as_bool().unwrap_or_default(),
                    "{input:?}"
                );
            }
            Err(error) => {
                assert_eq!(
                    Some(error.0.as_str()),
                    row.get("error").unwrap().as_str(),
                    "{input:?}"
                );
                assert!(!row.get("accepts").unwrap().as_bool().unwrap_or_default());
            }
        }
    }
}
