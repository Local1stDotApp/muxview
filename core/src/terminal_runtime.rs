use crate::prelude::*;

/// herdr-core's terminals or Rex's: neither keeps the session a terminal runs
/// (it is read off the process, `AgentProcessSession`) nor has hooks, so the
/// clients drive an agent in either the same way, through the commands each
/// takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TerminalRuntime {
    Core,
    Rex,
}

impl TerminalRuntime {
    pub const ALL: [TerminalRuntime; 2] = [TerminalRuntime::Core, TerminalRuntime::Rex];

    pub fn get(self, address: &str) -> String {
        match self {
            TerminalRuntime::Core => HerdrCore::get(address),
            TerminalRuntime::Rex => Rex::get(address),
        }
    }

    /// The agent in a `get` reply; `None` when the terminal runs none.
    pub fn agent(self, output: &str) -> Result<Option<HerdrAgent>> {
        match self {
            TerminalRuntime::Core => HerdrCore::agent(output),
            TerminalRuntime::Rex => Rex::agent(output),
        }
    }

    /// Whether a `get` reply names what its agent is blocked at: Claude Code
    /// tells either of a permission or a question (`"kind":"permission"`), and
    /// of any other dialog or panel only that one is open.
    pub fn names_question(self, output: &str) -> bool {
        match self {
            TerminalRuntime::Core => HerdrCore::names_question(output),
            TerminalRuntime::Rex => Rex::names_question(output),
        }
    }

    pub fn terminal_state(self, output: &str) -> Option<HerdrCoreTerminalState> {
        match self {
            TerminalRuntime::Core => HerdrCore::terminal_state(output),
            TerminalRuntime::Rex => Rex::terminal_state(output),
        }
    }

    pub fn send(self, address: &str, text: &str) -> String {
        match self {
            TerminalRuntime::Core => HerdrCore::send(address, text),
            TerminalRuntime::Rex => Rex::send(address, text),
        }
    }

    pub fn keys(self, address: &str, keys: &[String]) -> String {
        match self {
            TerminalRuntime::Core => HerdrCore::keys(address, keys),
            TerminalRuntime::Rex => Rex::keys(address, keys),
        }
    }

    pub fn check(self, output: &str) -> Result<()> {
        match self {
            TerminalRuntime::Core => HerdrCore::check(output),
            TerminalRuntime::Rex => Rex::check(output),
        }
    }

    /// The screen, or with `lines` that many lines of history above it too.
    pub fn read(self, address: &str, lines: Option<i32>) -> String {
        match self {
            TerminalRuntime::Core => HerdrCore::read(address, lines),
            TerminalRuntime::Rex => Rex::read(address, lines),
        }
    }

    /// The screen, printed as plain text.
    pub fn read_plain(self, address: &str) -> String {
        match self {
            TerminalRuntime::Core => HerdrCore::read(address, None),
            // Rex prints a screen with its styling, and history without it.
            TerminalRuntime::Rex => Rex::read(address, Some(0)),
        }
    }

    /// A `read`'s text; with `ansi`, with its colours where they are kept
    /// (Rex keeps them; core does not, see `AgentScreens::input_box`).
    pub fn screen(self, output: &str, ansi: bool) -> Result<String> {
        match self {
            TerminalRuntime::Core => HerdrCore::screen(output),
            TerminalRuntime::Rex => Rex::screen(output, ansi),
        }
    }

    pub fn close(self, address: &str) -> String {
        match self {
            TerminalRuntime::Core => HerdrCore::close(address),
            TerminalRuntime::Rex => Rex::close(address),
        }
    }
}
