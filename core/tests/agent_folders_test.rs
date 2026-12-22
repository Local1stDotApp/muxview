//! `AgentFolders`: its commands run in this machine's own `sh`.

use muxview_core::prelude::*;
use std::fs;
use std::process::Command;

mod temp_dir;
use temp_dir::TempDir;

fn sh(command: &str) -> String {
    let output = Command::new("/bin/sh")
        .args(["-c", command])
        .output()
        .unwrap();
    String::from_utf8(output.stdout).unwrap()
}

fn list(path: &str) -> Result<Vec<AgentFolder>> {
    AgentFolders::parse(&sh(&AgentFolders::list_command(path)), path)
}

fn names(folders: &[AgentFolder]) -> Vec<&str> {
    folders.iter().map(|folder| folder.name.as_str()).collect()
}

#[test]
fn lists_folders_and_links_to_them_the_hidden_ones_last() {
    let dir = TempDir::new("muxview-folders");
    for name in [
        "beans",
        "Apples",
        "it's here",
        "two words",
        ".config",
        "-dash",
    ] {
        fs::create_dir(dir.path().join(name)).unwrap();
    }
    fs::write(dir.path().join("notes.txt"), "a file").unwrap();
    std::os::unix::fs::symlink(dir.path().join("beans"), dir.path().join("link")).unwrap();
    std::os::unix::fs::symlink(dir.path().join("gone"), dir.path().join("broken")).unwrap();
    // Read as two lines it would name a folder that is not there.
    fs::create_dir(dir.path().join("line\nbreak")).unwrap();
    let found = list(dir.text()).unwrap();
    assert_eq!(
        vec![
            "-dash",
            "Apples",
            "beans",
            "it's here",
            "link",
            "two words",
            ".config"
        ],
        names(&found)
    );
    assert_eq!(format!("{}/beans", dir.text()), found[2].path);
    // A trailing slash names the same folder.
    assert_eq!(found, list(&format!("{}/", dir.text())).unwrap());
}

#[test]
fn an_empty_folder_lists_nothing_and_a_missing_one_says_so() {
    let dir = TempDir::new("muxview-folders");
    assert_eq!(0, list(dir.text()).unwrap().len());
    let gone = format!("{}/gone", dir.text());
    let error = list(&gone).unwrap_err();
    assert_eq!(format!("There is no folder {gone}"), error.message());
    // An answer cut short is no empty folder.
    assert!(AgentFolders::parse("beans/\n", dir.text()).is_err());
}

#[test]
fn the_root_lists_its_folders() {
    let found = AgentFolders::parse("usr/\nhome/\nxf-done\n", "/").unwrap();
    assert_eq!(vec!["home", "usr"], names(&found));
    assert_eq!("/home", found[0].path);
}

#[test]
fn makes_a_folder_and_takes_one_that_is_there() {
    let dir = TempDir::new("muxview-folders");
    let path = AgentFolders::new_path(dir.text(), " it's $new ").unwrap();
    assert_eq!(format!("{}/it's $new", dir.text()), path);
    for _ in 0..2 {
        AgentFolders::parse_made(&sh(&AgentFolders::make_command(&path))).unwrap();
        assert!(fs::metadata(&path).unwrap().is_dir());
    }
    // The server's own words say why it did not work.
    fs::write(dir.path().join("file"), "").unwrap();
    let taken = format!("{}/file", dir.text());
    let error = AgentFolders::parse_made(&sh(&AgentFolders::make_command(&taken))).unwrap_err();
    assert!(error.message().contains("File exists"), "{error}");
}

#[test]
fn a_new_folder_stays_in_its_parent() {
    for name in ["", "  ", ".", "..", "a/b", "/etc", "a\nb"] {
        assert_eq!(None, AgentFolders::new_path("/home/sam", name), "{name:?}");
    }
    assert_eq!(
        Some("/beans".to_string()),
        AgentFolders::new_path("/", "beans")
    );
}

#[test]
fn a_folder_s_parent() {
    assert_eq!(
        Some("/home/sam".to_string()),
        AgentFolders::parent("/home/sam/code/")
    );
    assert_eq!(Some("/".to_string()), AgentFolders::parent("/home"));
    assert_eq!(None, AgentFolders::parent("/"));
}
