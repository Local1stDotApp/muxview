use crate::prelude::*;
use std::sync::PoisonError;

/// The agents last seen waiting for an answer. Herdr reads such an agent as
/// unknown for 3–4 s now and then (seen 20 to 30 s after a start) while its
/// question stays on the screen. For up to [`BlockedMemory::HOLD_MILLIS`] it
/// counts as blocked still, so its mark does not go out for a moment and a
/// conversation opened just then shows the question.
pub struct BlockedMemory {
    /// By connection and agent id: since when a blocked agent has read
    /// unknown, None while it reads blocked.
    blocked: Mutex<HashMap<String, HashMap<String, Option<i64>>>>,
}

impl BlockedMemory {
    pub const HOLD_MILLIS: i64 = 5_000;

    pub fn new() -> Self {
        BlockedMemory {
            blocked: Mutex::new(HashMap::new()),
        }
    }

    /// The memory every list and conversation shares (one per process): the
    /// one that saw the question need not be the one that looks next.
    pub fn shared() -> &'static BlockedMemory {
        static SHARED: LazyLock<BlockedMemory> = LazyLock::new(BlockedMemory::new);
        &SHARED
    }

    /// `agents`, all that `connection` lists at `now_millis`, with the ones
    /// Herdr lost sight of at their question blocked still.
    pub fn hold(
        &self,
        connection: &str,
        agents: Vec<HerdrAgent>,
        now_millis: i64,
    ) -> Vec<HerdrAgent> {
        let mut blocked = self.blocked.lock().unwrap_or_else(PoisonError::into_inner);
        let before = blocked.remove(connection).unwrap_or_default();
        let mut after = HashMap::new();
        let held = agents
            .into_iter()
            .map(|agent| {
                let since = match agent.status {
                    HerdrAgentStatus::Blocked => None,
                    // A pane whose agent has left it reads unknown too.
                    HerdrAgentStatus::Unknown if agent.kind().is_some() => {
                        let Some(since) = before.get(&agent.id()) else {
                            return agent;
                        };
                        let since = since.unwrap_or(now_millis);
                        if now_millis - since >= Self::HOLD_MILLIS {
                            return agent;
                        }
                        Some(since)
                    }
                    _ => return agent,
                };
                after.insert(agent.id(), since);
                agent.with_status(HerdrAgentStatus::Blocked)
            })
            .collect();
        blocked.insert(connection.to_string(), after);
        held
    }
}

impl Default for BlockedMemory {
    fn default() -> Self {
        Self::new()
    }
}
