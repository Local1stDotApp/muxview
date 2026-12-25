//! A host whose commands run in this computer's `/bin/sh`, as a login shell
//! runs them, with a stand-in `herdr` first in the PATH that asks the test what
//! to print. So a script that looks at a screen and presses a key for what it
//! sees there does both for real.

#[path = "../temp_dir/mod.rs"]
mod temp_dir;

use std::os::unix::fs::PermissionsExt;
use std::process::{Command, Stdio};

use muxview_core::prelude::*;
use temp_dir::TempDir;

/// Prints its words into one pipe, and what comes back through another.
const HERDR: &str = "#!/bin/sh
for word; do printf '%s\\n' \"$word\"; done >\"$HOME/ask\"
cat \"$HOME/answer\"
";

pub struct ShellDesk {
    home: TempDir,
}

impl ShellDesk {
    /// `answer` gets the words of each `herdr` command and says what it prints.
    pub fn new(answer: impl Fn(&[&str]) -> String + Send + 'static) -> ShellDesk {
        let home = TempDir::new("muxview-shell-desk");
        let bin = home.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        std::fs::write(bin.join("herdr"), HERDR).unwrap();
        let may_run = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(bin.join("herdr"), may_run).unwrap();
        let pipes = ["ask", "answer"].map(|name| home.path().join(name));
        let made = Command::new("mkfifo").args(&pipes).status().unwrap();
        assert!(made.success());
        let [ask, reply] = pipes;
        // It waits for the next command until the test is over.
        std::thread::spawn(move || {
            while let Ok(asked) = std::fs::read_to_string(&ask) {
                let words: Vec<&str> = asked.lines().collect();
                // `grep -q` may have seen enough before the end.
                let _ = std::fs::write(&reply, answer(&words));
            }
        });
        ShellDesk { home }
    }

    pub fn exec(&self, command: &str) -> Vec<u8> {
        let script = AgentShell::login_script(command).expect("a login shell's command");
        let output = Command::new("/bin/sh")
            .args(["-c", &script])
            .env("HOME", self.home.path())
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(said.trim().is_empty(), "{said}\n{script}");
        output.stdout
    }
}
