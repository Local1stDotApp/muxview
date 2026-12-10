//! `AgentRemote::start` against a scripted Herdr: Continue on a session
//! whose tab, named after it, runs another session since a `/clear` typed
//! there. Herdr 0.9.5 refuses a name a live agent holds with
//! `agent_name_taken` (checked 2026-12-10).

use muxview_core::prelude::*;
use std::sync::Mutex;

const OLD: &str = "7c1e2a90-4b3d-4f5e-8a6b-0c9d8e7f6a5b";
const NEW: &str = "3f8b6d21-9e4c-4a7b-b1d2-5e6f7a8b9c0d";

/// Herdr on a server, answering each command by what it asks for, and
/// remembering every command it ran, its shell quoting taken out.
struct ScriptedHerdr {
    /// The tab the session ran in: its pane and the session Herdr names
    /// for it now, if any.
    holder: (&'static str, Option<&'static str>),
    commands: Mutex<Vec<String>>,
}

impl ScriptedHerdr {
    fn new(holder_session: Option<&'static str>) -> Arc<Self> {
        Arc::new(ScriptedHerdr {
            holder: ("w1:p4", holder_session),
            commands: Mutex::new(Vec::new()),
        })
    }

    fn agent_json(pane: &str, name: &str, session: Option<&str>) -> String {
        let session = session.map_or_else(String::new, |id| {
            format!(
                r#""agent_session":{{"agent":"claude","kind":"id","source":"herdr:claude","value":"{id}"}},"#
            )
        });
        format!(
            r#"{{"agent":"claude",{session}"agent_status":"idle","cwd":"/home/sam/code","focused":false,"interactive_ready":true,"name":"{name}","pane_id":"{pane}","tab_id":"w1:t9","workspace_id":"w1"}}"#
        )
    }

    fn holder_json(&self) -> String {
        Self::agent_json(self.holder.0, &HerdrCLI::agent_name(OLD), self.holder.1)
    }

    fn list(&self) -> String {
        format!(
            r#"{{"id":"cli:agent:list","result":{{"agents":[{}],"type":"agent_list"}}}}"#,
            self.holder_json()
        )
    }

    fn ran(&self, part: &str) -> Vec<String> {
        self.commands
            .lock()
            .unwrap()
            .iter()
            .filter(|command| command.contains(part))
            .cloned()
            .collect()
    }

    fn reply(&self, command: &str) -> String {
        let taken = HerdrCLI::agent_name(OLD);
        if command.contains("xf-session") {
            format!(
                "xf-session default\n{}\n\n{}\nxf-done\n",
                self.list(),
                HerdrCore::MISSING
            )
        } else if command.contains("agent start") {
            if command.contains(&taken) {
                format!(
                    r#"{{"error":{{"code":"agent_name_taken","message":"agent name {taken} is already used; candidates: pane_id={}"}},"id":"cli:agent:start"}}"#,
                    self.holder.0
                )
            } else {
                format!(
                    r#"{{"id":"cli:agent:start","result":{{"agent":{},"argv":["claude","--resume","{OLD}"],"type":"agent_started"}}}}"#,
                    Self::agent_json("w1:p9", "xf-fresh", Some(OLD))
                )
            }
        } else if command.contains("agent get") {
            if command.contains(&taken) {
                format!(
                    r#"{{"id":"cli:agent:get","result":{{"agent":{},"type":"agent_info"}}}}"#,
                    self.holder_json()
                )
            } else {
                r#"{"error":{"code":"agent_not_found","message":"no agent"},"id":"cli:agent:get"}"#
                    .to_string()
            }
        } else if command.contains("agent list") {
            self.list()
        } else if command.contains("workspace list") {
            r#"{"id":"cli:workspace:list","result":{"type":"workspace_list","workspaces":[{"active_tab_id":"w1:t1","agent_status":"idle","focused":true,"label":"code","number":1,"pane_count":1,"tab_count":1,"workspace_id":"w1"}]}}"#.to_string()
        } else if command.contains("tab create") {
            r#"{"id":"cli:tab:create","result":{"root_pane":{"agent_status":"unknown","cwd":"/home/sam/code","focused":false,"pane_id":"w1:p9","revision":0,"tab_id":"w1:t9","terminal_id":"term_9","workspace_id":"w1"},"type":"tab_created"}}"#.to_string()
        } else if command.contains("pane process-info") {
            r#"{"id":"cli:pane:process_info","result":{"process_info":{"foreground_process_group_id":15784,"foreground_processes":[{"argv":["-zsh"],"name":"zsh","pid":15784}],"pane_id":"w1:p9","shell_pid":15784},"type":"pane_process_info"}}"#.to_string()
        } else if command.contains("pane read") {
            "sam@studio code % \n".to_string()
        } else {
            String::new()
        }
    }
}

impl AgentHost for ScriptedHerdr {
    fn id(&self) -> String {
        "scripted-start".to_string()
    }

    fn name(&self) -> String {
        "studio".to_string()
    }

    fn uses_herdr(&self) -> bool {
        true
    }

    fn uses_rex(&self) -> bool {
        false
    }

    fn exec(&self, command: &str, _timeout_millis: i64) -> Result<Vec<u8>> {
        // Herdr's words arrive quoted for the login shell.
        let command: String = command
            .chars()
            .filter(|c| *c != '\'' && *c != '\\')
            .collect();
        let reply = self.reply(&command);
        self.commands.lock().unwrap().push(command);
        Ok(reply.into_bytes())
    }

    fn with_files(&self, _block: &mut dyn FnMut(&dyn AgentHostFiles) -> Result<()>) -> Result<()> {
        Err(AgentError::other("no files here"))
    }
}

fn continue_old(host: &Arc<ScriptedHerdr>) -> Result<HerdrAgent> {
    let remote = AgentRemote::new(host.clone());
    remote.start(
        AgentKind::Claude,
        "/home/sam/code",
        "Battery drain",
        Some(OLD),
        None,
        &AgentStartOptions::default(),
    )
}

/// The tab still wears the session's name but runs the one its `/clear`
/// began: Continue opens the session under a name of its own.
#[test]
fn continue_takes_a_new_name_from_a_tab_that_moved_on() {
    let host = ScriptedHerdr::new(Some(NEW));
    let agent = continue_old(&host).unwrap();
    assert_eq!("w1:p9", agent.pane_id);
    assert_eq!(Some(OLD), agent.session_id.as_deref());
    let starts = host.ran("agent start");
    assert_eq!(1, starts.len(), "{starts:?}");
    assert!(
        !starts[0].contains(&HerdrCLI::agent_name(OLD)),
        "{}",
        starts[0]
    );
    assert!(
        starts[0].contains(&format!("--resume {OLD}")),
        "{}",
        starts[0]
    );
    assert!(host.ran("pane close").is_empty());
}

/// Where Herdr names no session for that tab, it may still run this one:
/// no second copy. The start fails, the agent holding the name is not taken
/// for this one, and the new tab, left at its prompt, is closed.
#[test]
fn a_name_held_by_an_unknown_tab_fails_cleanly() {
    let host = ScriptedHerdr::new(None);
    let error = match continue_old(&host) {
        Err(AgentError::Herdr(error)) => error,
        other => panic!("expected a HerdrError, got {other:?}"),
    };
    assert_eq!("agent_name_taken", error.code);
    assert!(
        host.ran("report-agent-session")
            .iter()
            .all(|command| !command.contains("w1:p4"))
    );
    let closed = host.ran("pane close");
    assert_eq!(1, closed.len(), "{closed:?}");
    assert!(closed[0].contains("w1:p9"), "{}", closed[0]);
}
