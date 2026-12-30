//! Builds the definitions feature: with its real adapters when the core runs, or with
//! in-memory doubles for tests.
//!
//! [`Definitions`] is the feature as its commands and queries take it, as their first
//! argument: the workspace whose files it lists, the workers that read many of them at once, and the list
//! itself. The program's `main.rs` calls [`Definitions::real`], a test calls
//! [`Definitions::in_memory`]. This is the only file of the feature that names an adapter.

use std::sync::{Arc, Mutex};

use crate::definitions::internals::adapters::in_memory_workers::InMemoryWorkers;
use crate::definitions::internals::adapters::thread_workers::ThreadWorkers;
use crate::definitions::internals::domain::shared_list::SharedList;
use crate::definitions::internals::ports::workers::Workers;
use crate::workspace::main::Workspace;

pub struct Definitions {
    /// The files that are listed.
    pub(super) workspace: Arc<Workspace>,
    /// The list as it was read last. A reading is due from the start.
    pub(super) list: SharedList,
    /// Held for a whole reading, so that two never run at once. No search waits for it.
    pub(super) one_reading_at_a_time: Mutex<()>,
    // The ports, each filled by `real` and `in_memory` below.
    pub(super) workers: Arc<dyn Workers>,
}

impl Definitions {
    /// The feature as the running core uses it, with its real adapters.
    pub fn real(workspace: Arc<Workspace>) -> Self {
        // Each port's real adapter.
        Definitions::with_workers(workspace, Arc::new(ThreadWorkers))
    }

    /// The feature as a test uses it: on the given workspace, which is itself in memory, and with every file read in turn
    /// on the thread that asks.
    pub fn in_memory(workspace: Arc<Workspace>) -> Self {
        // Each port's in-memory double.
        Definitions::with_workers(workspace, Arc::new(InMemoryWorkers))
    }

    fn with_workers(workspace: Arc<Workspace>, workers: Arc<dyn Workers>) -> Self {
        Self {
            workspace,
            list: SharedList::default(),
            one_reading_at_a_time: Mutex::default(),
            workers,
        }
    }
}
