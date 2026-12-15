use crate::prelude::*;

/// How many of one agent's sessions on a server need the person or are busy,
/// for the meta line of its app row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct AgentLiveSummary {
    /// At an approval or question dialog.
    pub waiting: i32,
    pub working: i32,
}

impl AgentLiveSummary {
    /// Counts by agent. Panes running something else are left out, and so is
    /// an agent none of whose sessions waits or works.
    pub fn by_kind(agents: &[HerdrAgent]) -> IndexMap<AgentKind, AgentLiveSummary> {
        let mut found: IndexMap<AgentKind, AgentLiveSummary> = IndexMap::new();
        for agent in agents {
            let Some(kind) = agent.kind() else {
                continue;
            };
            match agent.status {
                HerdrAgentStatus::Blocked => found.entry(kind).or_default().waiting += 1,
                HerdrAgentStatus::Working => found.entry(kind).or_default().working += 1,
                _ => {}
            }
        }
        found
    }
}
