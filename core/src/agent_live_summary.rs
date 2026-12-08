// Port of agent/AgentLiveSummary.kt in android/agent-core/src/main/kotlin/app/local1st/muxview.
// Owner: G3

use crate::prelude::*;

/// How many of one agent's sessions on a server need the person or are
/// busy, for the meta line of its app row.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct AgentLiveSummary {
    /// At an approval or question dialog.
    pub waiting: i32,
    pub working: i32,
}

impl AgentLiveSummary {
    pub fn is_quiet(&self) -> bool {
        self.waiting == 0 && self.working == 0
    }

    /// Counts per agent kind; panes running something else are left out. A
    /// kind shows up once one of its sessions waits or works, as in the
    /// Kotlin, which stores a count only then.
    pub fn by_kind(agents: &[HerdrAgent]) -> IndexMap<AgentKind, AgentLiveSummary> {
        let mut result: IndexMap<AgentKind, AgentLiveSummary> = IndexMap::new();
        for agent in agents {
            let Some(kind) = agent.kind() else {
                continue;
            };
            let summary = result.get(&kind).cloned().unwrap_or_default();
            match agent.status {
                HerdrAgentStatus::Blocked => {
                    result.insert(
                        kind,
                        AgentLiveSummary {
                            waiting: summary.waiting.wrapping_add(1),
                            ..summary
                        },
                    );
                }
                HerdrAgentStatus::Working => {
                    result.insert(
                        kind,
                        AgentLiveSummary {
                            working: summary.working.wrapping_add(1),
                            ..summary
                        },
                    );
                }
                HerdrAgentStatus::Idle | HerdrAgentStatus::Done | HerdrAgentStatus::Unknown => {}
            }
        }
        result
    }
}
