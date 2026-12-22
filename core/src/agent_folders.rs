use crate::prelude::*;

/// A folder on the server that a new session can start in.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AgentFolder {
    pub name: String,
    pub path: String,
}

/// Folders on the server, for picking where a new session starts: one the
/// agent has not worked in yet, or one made for it.
pub struct AgentFolders;

impl AgentFolders {
    pub const DONE_MARKER: &str = "xf-done";
    const MISSING_MARKER: &str = "xf-no-folder";
    const DENIED_MARKER: &str = "xf-denied";

    /// Lists the folders in `path`, one to a line, links to folders among
    /// them. A name with a line break in it is left out: it would read as two.
    pub fn list_command(path: &str) -> String {
        let quoted = AgentShell::quote(&AgentPath::standardized(path));
        AgentShell::posix(&[
            format!(
                "[ -d {quoted} ] || {{ echo {}; exit 0; }}",
                Self::MISSING_MARKER
            ),
            format!(
                "{{ cd {quoted} && [ -r . ]; }} 2>/dev/null || {{ echo {}; exit 0; }}",
                Self::DENIED_MARKER
            ),
            r#"nl=$(printf '\nx')"#.to_string(),
            "nl=${nl%x}".to_string(),
            concat!(
                r#"for it in * .*; do case "$it" in .|..|*"$nl"*) continue ;; esac; "#,
                r#"[ -d "$it" ] && printf '%s/\n' "$it"; done"#,
            )
            .to_string(),
            format!("echo {}", Self::DONE_MARKER),
        ])
    }

    /// The folders `list_command` found in `path`, by name whatever the
    /// case, the hidden ones last.
    pub fn parse(output: &str, path: &str) -> Result<Vec<AgentFolder>> {
        let path = AgentPath::standardized(path);
        let lines: Vec<&str> = output
            .split('\n')
            .map(|line| line.strip_suffix('\r').unwrap_or(line))
            .collect();
        if lines.contains(&Self::MISSING_MARKER) {
            return Err(AgentError::io(format!("There is no folder {path}")));
        }
        if lines.contains(&Self::DENIED_MARKER) {
            return Err(AgentError::io(format!("{path}: Permission denied")));
        }
        let Some(end) = lines.iter().rposition(|&line| line == Self::DONE_MARKER) else {
            return Err(AgentError::io(
                "The server did not finish listing the folders",
            ));
        };
        let mut found: Vec<AgentFolder> = lines[..end]
            .iter()
            .filter_map(|line| line.strip_suffix('/'))
            .filter(|name| !name.is_empty())
            .map(|name| AgentFolder {
                name: name.to_string(),
                path: Self::child(&path, name),
            })
            .collect();
        found.sort_by_cached_key(|folder| {
            (
                folder.name.starts_with('.'),
                folder.name.to_lowercase(),
                folder.name.clone(),
            )
        });
        Ok(found)
    }

    /// The path of the new folder `name` in `parent`; None for a name no
    /// folder can have, or one that would land elsewhere.
    pub fn new_path(parent: &str, name: &str) -> Option<String> {
        let name = name.trim();
        if name.is_empty()
            || name == "."
            || name == ".."
            || name.contains('/')
            || name.chars().any(char::is_control)
        {
            return None;
        }
        Some(Self::child(&AgentPath::standardized(parent), name))
    }

    /// Makes the folder at `path`; one that is there already is taken as it is.
    pub fn make_command(path: &str) -> String {
        let quoted = AgentShell::quote(path);
        AgentShell::posix(&[format!(
            "{{ [ -d {quoted} ] || mkdir {quoted}; }} 2>&1 && echo {}",
            Self::DONE_MARKER
        )])
    }

    /// The server's own words when `make_command` failed.
    pub fn parse_made(output: &str) -> Result<()> {
        let said: Vec<&str> = output.lines().map(str::trim).collect();
        if said.contains(&Self::DONE_MARKER) {
            return Ok(());
        }
        let said = said.join("\n");
        let said = said.trim();
        Err(AgentError::io(if said.is_empty() {
            "The server did not make the folder"
        } else {
            said
        }))
    }

    /// The folder that holds `path`; None for `/`.
    pub fn parent(path: &str) -> Option<String> {
        let path = AgentPath::standardized(path);
        if path == "/" || !path.starts_with('/') {
            return None;
        }
        Some(AgentPath::deleting_last_component(&path))
    }

    fn child(parent: &str, name: &str) -> String {
        if parent.ends_with('/') {
            format!("{parent}{name}")
        } else {
            format!("{parent}/{name}")
        }
    }
}
