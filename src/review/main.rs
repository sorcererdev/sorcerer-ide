//! Builds the review feature: with its real adapters when the core runs, or with
//! in-memory doubles for tests.
//!
//! [`Review`] is the feature as its commands and queries take it, as their first
//! argument: what is to review, behind the feature's own lock, the features beneath it, and the clock that says
//! when an agent made its first change. The program's `main.rs` calls [`Review::real`], a test calls
//! [`Review::in_memory`]. This is the only file of the feature that names an adapter.

use std::sync::Arc;

use crate::agents::main::Agents;
use crate::documents::main::Documents;
use crate::platform::adapters::system_clock::SystemClock;
use crate::platform::ports::clock::Clock;
use crate::review::internals::domain::held_review::HeldReview;
use crate::workspace::main::Workspace;

pub struct Review {
    // The ports, each filled by `real` and `in_memory` below.
    pub(super) clock: Arc<dyn Clock>,
    /// The workspace whose files are reviewed.
    pub(super) workspace: Arc<Workspace>,
    /// The sessions, which say what the client of an agent is.
    pub(super) agents: Arc<Agents>,
    /// The documents, in whose history a reject is a step.
    pub(super) documents: Arc<Documents>,
    pub(super) held: HeldReview,
}

impl Review {
    /// The feature as the running core uses it, with its real adapters.
    pub fn real(workspace: Arc<Workspace>, agents: Arc<Agents>, documents: Arc<Documents>) -> Self {
        // Each port's real adapter.
        Self::with(workspace, agents, documents, Arc::new(SystemClock))
    }

    /// The feature with an in-memory double for every adapter, for tests: nothing touches the
    /// disk, the network or the real clock, so a test is fast, deterministic and isolated. The clock is the
    /// test's.
    pub fn in_memory(
        workspace: Arc<Workspace>,
        agents: Arc<Agents>,
        documents: Arc<Documents>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self::with(workspace, agents, documents, clock)
    }

    fn with(
        workspace: Arc<Workspace>,
        agents: Arc<Agents>,
        documents: Arc<Documents>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            clock,
            workspace,
            agents,
            documents,
            held: HeldReview::of_the_run(1),
        }
    }
}
