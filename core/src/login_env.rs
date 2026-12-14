// No Kotlin file of its own: the Kotlin and Swift cores still start a login
// shell for every command meant for one, until the apps move onto this core.
// Owner: F

use crate::prelude::*;
use std::sync::{Condvar, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// The login shell's environment, read once and given to every command meant
/// for the login shell ([`AgentShell::login`]) in place of a login shell of
/// its own.
///
/// The core hands Herdr's commands (and Rex's, herdr-core's, the agent
/// check) to the person's login shell, so they find `herdr` and the agents'
/// panes get the PATH and settings the person has at the desk. But a login
/// shell reads the person's whole profile, and the clients look every 2
/// seconds for each conversation that is open. So the login shell prints its
/// environment once, again after [`LoginEnv::FOR`], and each of those
/// commands runs its script in `/bin/sh` with that environment and nothing
/// else (`env -i`). Nothing is written on the server. Where the environment
/// can't be read, the commands go to the login shell as they are.
pub struct LoginEnv;

impl LoginEnv {
    /// How long one read is used, so a change to the person's profile reaches
    /// the clients without a restart. A read that failed is tried again only
    /// as late.
    pub const FOR: Duration = Duration::from_secs(10 * 60);

    /// How long the login shell may take to start and print its environment,
    /// whatever time the command that needed it has.
    pub const READ_MILLIS: i64 = 10_000;

    /// The line the login shell prints before its environment: a profile may
    /// print text of its own first.
    pub const MARKER: &str = "xf-login-env";

    /// What follows the environment once `env -0` printed all of it. A read
    /// cut short, or an `env` that has no `-0`, leaves it out.
    pub const END_MARKER: &str = "xf-login-env-end";

    /// Variables the shell that printed them set for itself.
    const SHELL_OWN: [&str; 4] = ["PWD", "OLDPWD", "SHLVL", "_"];

    /// The command that prints the login shell's environment: `MARKER` on a
    /// line of its own, each variable ended by a NUL, then `END_MARKER`.
    pub fn command() -> String {
        let script = format!(
            r"printf '\n%s\n' {}; env -0 && printf '%s\n' {}",
            Self::MARKER,
            Self::END_MARKER
        );
        format!("{}{}", AgentShell::LOGIN_PREFIX, AgentShell::quote(&script))
    }

    /// The variables [`LoginEnv::command`] printed, in its order. Left out:
    /// names a shell can't take (an exported bash function's
    /// `BASH_FUNC_name%%`), variables that aren't UTF-8, and the printing
    /// shell's own `PWD`, `OLDPWD`, `SHLVL` and `_`. `None` unless the output
    /// is whole and holds PATH.
    pub fn parse(output: &[u8]) -> Option<Vec<(String, String)>> {
        let start = format!("\n{}\n", Self::MARKER);
        let printed = &output[find(output, start.as_bytes())? + start.len()..];
        // The last variable's NUL, then the end marker.
        let end = format!("\0{}\n", Self::END_MARKER);
        let printed = &printed[..find(printed, end.as_bytes())?];
        let vars: Vec<(String, String)> = printed
            .split(|&byte| byte == 0)
            .filter_map(|pair| {
                let (name, value) = std::str::from_utf8(pair).ok()?.split_once('=')?;
                (Self::is_name(name) && !Self::SHELL_OWN.contains(&name))
                    .then(|| (name.to_string(), value.to_string()))
            })
            .collect();
        vars.iter().any(|(name, _)| name == "PATH").then_some(vars)
    }

    /// What a script meant for the login shell runs behind with `vars` for
    /// its whole environment: `exec env -i 'NAME=VALUE' … /bin/sh -c `, the
    /// script's quoted text to follow. Each variable is one quoted word, so
    /// its spaces, quotes and line breaks reach the script as they were.
    pub fn runner(vars: &[(String, String)]) -> String {
        let mut runner = String::from("exec env -i");
        for (name, value) in vars {
            runner.push(' ');
            runner.push_str(&AgentShell::quote(&format!("{name}={value}")));
        }
        runner.push_str(" /bin/sh -c ");
        runner
    }

    /// A letter or `_`, then letters, digits and `_`: a name `sh` takes.
    fn is_name(name: &str) -> bool {
        let mut chars = name.chars();
        chars
            .next()
            .is_some_and(|first| first == '_' || first.is_ascii_alphabetic())
            && chars.all(|c| c == '_' || c.is_ascii_alphanumeric())
    }
}

/// Where `needle` first starts in `haystack`.
fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// A host whose commands meant for the login shell run with [`LoginEnv`]:
/// the login shell's environment, read through the host when a first such
/// command needs it, and again by the first one after [`LoginEnv::FOR`]. Any
/// other command, and everything that isn't a command, goes to the host as
/// it is. Wrap a host once and keep the wrapper: clones share what was read.
///
/// While a read is under way, the other commands run with the read before it;
/// before the first read is done they wait for it, as long as a read may
/// take. A read that fails, or prints no PATH, leaves the commands to the
/// login shell until it is tried again.
#[derive(Clone)]
pub struct LoginEnvHost {
    host: Arc<dyn AgentHost>,
    env: Arc<LoginEnvState>,
}

struct LoginEnvState {
    read: Mutex<LoginEnvRead>,
    /// Wakes the commands waiting for a first read.
    done: Condvar,
    /// How long one read is used.
    read_for: Duration,
}

#[derive(Default)]
struct LoginEnvRead {
    /// When the last read ended, and what a script runs behind after it
    /// (`LoginEnv::runner`); `None` when it failed.
    last: Option<(Instant, Option<Arc<str>>)>,
    /// A read is under way.
    reading: bool,
}

impl LoginEnvHost {
    pub fn new(host: Arc<dyn AgentHost>) -> Self {
        Self::reading_every(host, LoginEnv::FOR)
    }

    /// With the environment read again after `read_for` rather than
    /// [`LoginEnv::FOR`].
    pub fn reading_every(host: Arc<dyn AgentHost>, read_for: Duration) -> Self {
        LoginEnvHost {
            host,
            env: Arc::new(LoginEnvState {
                read: Mutex::default(),
                done: Condvar::new(),
                read_for,
            }),
        }
    }

    /// The host the commands run on.
    pub fn host(&self) -> &Arc<dyn AgentHost> {
        &self.host
    }

    /// What a script meant for the login shell runs behind now; `None` to
    /// leave it to the login shell.
    fn runner(&self) -> Option<Arc<str>> {
        let env = &*self.env;
        let mut read = env.lock();
        let waited = Instant::now();
        loop {
            match &read.last {
                Some((at, runner)) if at.elapsed() < env.read_for => return runner.clone(),
                // Another command is reading it again: the last read holds until then.
                Some((_, runner)) if read.reading => return runner.clone(),
                None if read.reading => {
                    let left = Duration::from_millis(LoginEnv::READ_MILLIS.unsigned_abs())
                        .saturating_sub(waited.elapsed());
                    if left.is_zero() {
                        return None;
                    }
                    read = env
                        .done
                        .wait_timeout(read, left)
                        .unwrap_or_else(PoisonError::into_inner)
                        .0;
                }
                _ => break,
            }
        }
        read.reading = true;
        drop(read);
        let mut reading = Reading { env, runner: None };
        reading.runner = self
            .host
            .exec(&LoginEnv::command(), LoginEnv::READ_MILLIS)
            .ok()
            .and_then(|output| LoginEnv::parse(&output))
            .map(|vars| Arc::from(LoginEnv::runner(&vars)));
        let runner = reading.runner.clone();
        drop(reading);
        runner
    }
}

impl LoginEnvState {
    fn lock(&self) -> MutexGuard<'_, LoginEnvRead> {
        self.read.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A read under way. Once it ends, by returning or by a panic in the host
/// (which counts as a failed read), what it found becomes the last read and
/// the commands waiting for it go on.
struct Reading<'a> {
    env: &'a LoginEnvState,
    runner: Option<Arc<str>>,
}

impl Drop for Reading<'_> {
    fn drop(&mut self) {
        let mut read = self.env.lock();
        read.last = Some((Instant::now(), self.runner.take()));
        read.reading = false;
        drop(read);
        self.env.done.notify_all();
    }
}

impl AgentHost for LoginEnvHost {
    fn id(&self) -> String {
        self.host.id()
    }

    fn name(&self) -> String {
        self.host.name()
    }

    fn uses_herdr(&self) -> bool {
        self.host.uses_herdr()
    }

    fn uses_rex(&self) -> bool {
        self.host.uses_rex()
    }

    fn exec(&self, command: &str, timeout_millis: i64) -> Result<Vec<u8>> {
        if let Some(script) = AgentShell::login_script(command)
            && let Some(runner) = self.runner()
        {
            let command = format!("{runner}{}", AgentShell::quote(&script));
            return self.host.exec(&command, timeout_millis);
        }
        self.host.exec(command, timeout_millis)
    }

    fn with_files(&self, block: &mut dyn FnMut(&dyn AgentHostFiles) -> Result<()>) -> Result<()> {
        self.host.with_files(block)
    }
}
