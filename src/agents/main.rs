//! Builds the agents feature: with its real adapters when the core runs, or with
//! in-memory doubles for tests.
//!
//! [`Agents`] is the feature as its commands and queries take it, as their first
//! argument: the sessions connected now, the programs that the core may start for an agent, the clock that says when each
//! session connected, and the random bytes that tickets are made of. The ways of building it say which adapters are used:
//! the program's `main.rs` calls [`Agents::real`], a test calls [`Agents::in_memory`], or
//! [`Agents::in_memory_with_programs`] when it starts programs. This is the only file of the feature that names an
//! adapter.

use std::path::Path;
use std::sync::Arc;

#[cfg(unix)]
use crate::agents::internals::adapters::claude_program::ClaudeProgram;
#[cfg(not(unix))]
use crate::agents::internals::adapters::refused_agent_programs::RefusedAgentPrograms;
use crate::agents::internals::domain::connected_sessions::ConnectedSessions;
use crate::agents::internals::domain::program_start::ConversationId;
use crate::agents::internals::ports::agent_programs::{AgentPrograms, RunningProgram};
use crate::platform::adapters::counted_random_bytes::CountedRandomBytes;
use crate::platform::adapters::system_clock::SystemClock;
use crate::platform::adapters::system_random_bytes::SystemRandomBytes;
use crate::platform::ports::clock::Clock;
use crate::platform::ports::random_bytes::RandomBytes;

#[cfg(unix)]
pub use crate::agents::internals::adapters::claude_program::program_on_the_path;
pub use crate::agents::internals::adapters::in_memory_agent_programs::{StartedAs, TestPrograms};

pub struct Agents {
    /// The sessions connected now, and those that are expected.
    pub(super) connected: ConnectedSessions,
    // The ports, each filled by `real` and `in_memory` below.
    pub(super) agent_programs: Arc<dyn AgentPrograms>,
    pub(super) clock: Arc<dyn Clock>,
    pub(super) random: Arc<dyn RandomBytes>,
}

/// A program that `start_program` started, for `stop_program`. Dropping it stops nothing.
#[derive(Clone)]
pub struct StartedProgram {
    pub(super) running: Arc<dyn RunningProgram>,
    /// The name of its conversation, by which a later program could go on with it.
    pub conversation: ConversationId,
}

impl Agents {
    /// The feature as the running core uses it, with its real adapters: no session is connected,
    /// the system clock says when one connects, and programs run in `root`, the root of the repository.
    pub fn real(root: &Path) -> Self {
        Self {
            connected: ConnectedSessions::default(),
            // Each port's real adapter.
            agent_programs: programs_of_this_system(root),
            clock: Arc::new(SystemClock),
            random: Arc::new(SystemRandomBytes),
        }
    }

    /// The feature with an in-memory double for every adapter, for tests: nothing touches the
    /// disk, the network or the real clock, so a test is fast, deterministic and isolated. The
    /// clock is the test's, so it says how long each session has been connected.
    pub fn in_memory(clock: Arc<dyn Clock>) -> Self {
        Self::in_memory_with_programs(clock).0
    }

    /// The feature as [`Agents::in_memory`] builds it, and the programs that it starts, of which a test says what they
    /// print.
    pub fn in_memory_with_programs(clock: Arc<dyn Clock>) -> (Self, TestPrograms) {
        let programs = TestPrograms::default();
        let agents = Self {
            connected: ConnectedSessions::default(),
            // Each port's in-memory double.
            agent_programs: Arc::new(programs.clone()),
            clock,
            random: Arc::new(CountedRandomBytes::default()),
        };
        (agents, programs)
    }
}

#[cfg(unix)]
fn programs_of_this_system(root: &Path) -> Arc<dyn AgentPrograms> {
    Arc::new(ClaudeProgram::in_folder(root))
}

#[cfg(not(unix))]
fn programs_of_this_system(_: &Path) -> Arc<dyn AgentPrograms> {
    Arc::new(RefusedAgentPrograms)
}
