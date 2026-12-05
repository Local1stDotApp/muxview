//! Which messages are the bridge's own commands.
//!
//! Only a message that starts with `//` is for the bridge. Everything else
//! goes to the agent through Herdr exactly as typed, so `/model`, `/new` or
//! `/stop` do what they do at the desk, and the bridge's commands add
//! something new instead of changing what people already know.

pub const PREFIX: &str = "//";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route<'a> {
    Bridge(Command<'a>),
    Agent(&'a str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command<'a> {
    /// Stops the agent's turn, as Esc does at the desk.
    Stop,
    /// Sets the folder the group's new sessions start in.
    Dir(&'a str),
    /// Carries on an earlier session in a new topic: the one named, or a
    /// list to pick from.
    Resume(&'a str),
    Help,
    /// A `//` word the bridge does not know. It is not passed on: a typo
    /// would otherwise reach the agent as a message.
    Unknown(&'a str),
}

impl Command<'_> {
    /// Every command, for `//help`.
    pub const ALL: [(&'static str, &'static str); 4] = [
        ("stop", "stop the agent's turn, as Esc does at the desk"),
        (
            "dir <folder>",
            "set the folder this group's new sessions start in",
        ),
        (
            "resume [session]",
            "carry on an earlier session in this new topic",
        ),
        ("help", "list these commands"),
    ];
}

pub fn route(text: &str) -> Route<'_> {
    let Some(rest) = text.trim_start().strip_prefix(PREFIX) else {
        return Route::Agent(text);
    };
    let rest = rest.trim();
    let word = rest.split_whitespace().next().unwrap_or_default();
    let argument = rest[word.len()..].trim();
    let command = match word.to_ascii_lowercase().as_str() {
        "stop" => Command::Stop,
        "dir" => Command::Dir(argument),
        "resume" => Command::Resume(argument),
        "help" | "" => Command::Help,
        _ => Command::Unknown(word),
    };
    Route::Bridge(command)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slash_commands_go_to_the_agent_unchanged() {
        for text in [
            "/stop",
            "/model opus",
            "/new",
            "fix the build",
            "a // in the middle",
        ] {
            assert_eq!(route(text), Route::Agent(text));
        }
    }

    #[test]
    fn double_slash_is_the_bridge() {
        assert_eq!(route("//stop"), Route::Bridge(Command::Stop));
        assert_eq!(route("  //STOP now"), Route::Bridge(Command::Stop));
        assert_eq!(route("//"), Route::Bridge(Command::Help));
        assert_eq!(route("//help"), Route::Bridge(Command::Help));
        assert_eq!(route("//resume"), Route::Bridge(Command::Resume("")));
        assert_eq!(
            route("//resume 8bb3"),
            Route::Bridge(Command::Resume("8bb3"))
        );
        assert_eq!(route("//stpo"), Route::Bridge(Command::Unknown("stpo")));
        assert_eq!(
            route("//dir  ~/src/my app "),
            Route::Bridge(Command::Dir("~/src/my app"))
        );
        assert_eq!(route("//dir"), Route::Bridge(Command::Dir("")));
    }
}
