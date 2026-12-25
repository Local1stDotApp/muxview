use std::collections::hash_map::Entry;
use std::marker::PhantomData;
use std::sync::{Condvar, MutexGuard, PoisonError};
use std::thread::ThreadId;

use crate::prelude::*;

/// The keys of one agent, which one task at a time presses: a message typed
/// into the picker another task has open is lost, and its Enter saves what the
/// picker stands at. Kept until dropped, for the thread that took them; that
/// one may take them again meanwhile. The others wait.
///
/// It holds for the calls of this process. Someone at the desk, or another
/// client, is only noticed by looking right before a key is pressed (see
/// `AgentRemote::press_at`).
#[derive(Debug)]
pub struct AgentKeys {
    agent: String,
    /// It is the thread's own.
    here: PhantomData<*const ()>,
}

struct Holder {
    thread: ThreadId,
    times: usize,
}

static HELD: LazyLock<Mutex<HashMap<String, Holder>>> = LazyLock::new(Mutex::default);
static LET_GO: Condvar = Condvar::new();

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl AgentKeys {
    fn take(agent: String) -> AgentKeys {
        let thread = std::thread::current().id();
        let mut held = lock(&HELD);
        loop {
            match held.entry(agent.clone()) {
                Entry::Vacant(free) => {
                    free.insert(Holder { thread, times: 1 });
                    break;
                }
                Entry::Occupied(mut mine) if mine.get().thread == thread => {
                    mine.get_mut().times += 1;
                    break;
                }
                Entry::Occupied(_) => {}
            }
            held = LET_GO.wait(held).unwrap_or_else(PoisonError::into_inner);
        }
        AgentKeys {
            agent,
            here: PhantomData,
        }
    }
}

impl Drop for AgentKeys {
    fn drop(&mut self) {
        let mut held = lock(&HELD);
        if let Entry::Occupied(mut mine) = held.entry(std::mem::take(&mut self.agent)) {
            mine.get_mut().times -= 1;
            if mine.get().times == 0 {
                mine.remove();
                LET_GO.notify_all();
            }
        }
    }
}

impl AgentRemote {
    /// Waits for the keys of `agent`, and keeps the other tasks of this process
    /// from them until the returned value goes. A message, a stop and each step
    /// of a switch take them by themselves; what looks at the screen and then
    /// presses a key for it takes them before the look.
    #[must_use]
    pub fn keys_of(&self, agent: &HerdrAgent) -> AgentKeys {
        AgentKeys::take(self.key_of(&agent.id()))
    }
}

/// What the clients of this process put in their own box after a Stop, by
/// agent. Claude Code keeps it in its box as well.
static TAKEN_BACK: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Mutex::default);

impl AgentRemote {
    fn key_of(&self, agent: &str) -> String {
        format!("{}|{agent}", self.host.id())
    }

    /// A client's box holds `text` now, which the agent `id` put back in its
    /// own.
    pub fn took_back(&self, id: &str, text: &str) {
        lock(&TAKEN_BACK).insert(self.key_of(id), text.to_string());
    }

    /// Whether all that the agent's box holds is what a client took back.
    pub(crate) fn is_taken_back(&self, agent: &HerdrAgent, held: &ClaudeInputBox) -> bool {
        lock(&TAKEN_BACK)
            .get(&self.key_of(&agent.id()))
            .is_some_and(|text| held.shows(text))
    }
}
