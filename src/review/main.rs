//! Builds the review feature: with its real adapters when the core runs, or with
//! in-memory doubles for tests.
//!
//! [`Review`] is the feature as its commands and queries take it, as their first
//! argument: what is to review, behind the feature's own lock, the store it is kept in, the features beneath it, and the
//! clock that says when an agent made its first change. The program's `main.rs` calls [`Review::real`], a test calls
//! [`Review::in_memory`]. This is the only file of the feature that names an adapter.

use std::path::Path;
use std::sync::Arc;

use crate::agents::main::Agents;
use crate::documents::main::Documents;
use crate::platform::adapters::system_clock::SystemClock;
use crate::platform::ports::clock::Clock;
use crate::review::internals::adapters::in_memory_review_store::InMemoryReviewStore;
use crate::review::internals::adapters::json_review_store::JsonReviewStore;
use crate::review::internals::domain::held_review::HeldReview;
use crate::review::internals::domain::store_lock::StoreLock;
use crate::review::internals::ports::review_store::ReviewStore;
use crate::workspace::main::Workspace;

pub struct Review {
    // The ports, each filled by `real` and `in_memory` below.
    // (`in_memory` fills them through `in_memory_with`.)
    pub(super) clock: Arc<dyn Clock>,
    pub(super) review_store: Arc<dyn ReviewStore>,
    /// Taken by whoever reads or writes the store, before the review's lock and never after it.
    pub(super) store_lock: StoreLock,
    /// The workspace whose files are reviewed.
    pub(super) workspace: Arc<Workspace>,
    /// The sessions, which say what the client of an agent is.
    pub(super) agents: Arc<Agents>,
    /// The documents, in whose history a reject is a step.
    pub(super) documents: Arc<Documents>,
    pub(super) held: HeldReview,
}

impl Review {
    /// The feature as the running core uses it, with its real adapters, over the core's `workspace` of the repository at
    /// `root`.
    ///
    /// It touches no file by itself. The command `restore_review` reads what was kept, and until then nothing is written. A
    /// client of the core builds this too and never restores, so it leaves the store alone.
    pub fn real(
        workspace: Arc<Workspace>,
        agents: Arc<Agents>,
        documents: Arc<Documents>,
        root: &Path,
    ) -> Self {
        // Each port's real adapter.
        let review_store = Arc::new(JsonReviewStore::of_the_repository_at(root));
        let clock = Arc::new(SystemClock);
        Self::with(workspace, agents, documents, clock, review_store)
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
        Self::in_memory_with(workspace, agents, documents, clock, &TestStore::default())
    }

    /// The same with the store `store`. A test gives it to a second core later, which then reads what the first one kept.
    pub fn in_memory_with(
        workspace: Arc<Workspace>,
        agents: Arc<Agents>,
        documents: Arc<Documents>,
        clock: Arc<dyn Clock>,
        store: &TestStore,
    ) -> Self {
        let review_store = Arc::clone(&store.0) as Arc<dyn ReviewStore>;
        Self::with(workspace, agents, documents, clock, review_store)
    }

    fn with(
        workspace: Arc<Workspace>,
        agents: Arc<Agents>,
        documents: Arc<Documents>,
        clock: Arc<dyn Clock>,
        review_store: Arc<dyn ReviewStore>,
    ) -> Self {
        Self {
            clock,
            review_store,
            store_lock: StoreLock::default(),
            workspace,
            agents,
            documents,
            held: HeldReview::of_the_run(1),
        }
    }
}

/// The store in memory behind the review built by [`Review::in_memory_with`]. A test shares it between two cores, one
/// after the other, as the file on the disk is shared by a core and the next.
#[derive(Clone, Default)]
pub struct TestStore(Arc<InMemoryReviewStore>);

impl TestStore {
    /// How often something was written.
    pub fn writes(&self) -> usize {
        self.0.writes()
    }
}
