//! Builds the documents feature: with its real adapters when the core runs, or with
//! in-memory doubles for tests.
//!
//! [`Documents`] is the feature as its commands and queries take it, as their first
//! argument: the workspace its blocks' files are read from, the documents behind the
//! feature's own lock, and the store that keeps them between two runs of the core. The program's
//! `main.rs` calls [`Documents::real`] and a test calls [`Documents::in_memory`], or
//! [`Documents::in_memory_with`] when it starts a second core on the store of the first.
//! This is the only file of the feature that names an adapter.

use std::path::Path;
use std::sync::Arc;

use crate::documents::internals::adapters::in_memory_document_store::InMemoryDocumentStore;
use crate::documents::internals::adapters::json_document_store::JsonDocumentStore;
use crate::documents::internals::domain::held_documents::HeldDocuments;
use crate::documents::internals::domain::offers::Offers;
use crate::documents::internals::domain::store_lock::StoreLock;
use crate::documents::internals::ports::document_store::DocumentStore;
use crate::workspace::main::Workspace;

pub struct Documents {
    // The ports, each filled by `real` and `in_memory` below.
    // (`in_memory` fills them through `in_memory_with`.)
    pub(super) document_store: Arc<dyn DocumentStore>,
    /// Taken by whoever reads or writes the store, before the documents' lock and never after it.
    pub(super) store_lock: StoreLock,
    /// The workspace that holds the blocks' files. Every text is read from it, never kept here.
    pub(super) workspace: Arc<Workspace>,
    /// Every document opened, by name, and what waits to be told of them.
    pub(super) held: HeldDocuments,
    /// What agents offer to show, until it is on the block that asked. It is in no document.
    pub(super) offers: Offers,
}

impl Documents {
    /// The feature as the running core uses it, over the core's `workspace` of the repository at `root`,
    /// holding one empty document, `main`, so that `document` and `add` work on a fresh core.
    ///
    /// It touches no file by itself. The command `restore_documents` reads what was kept, and until then
    /// nothing is written. A client of the core and an agent's bridge build this too and never restore, so
    /// they leave the store alone.
    pub fn real(workspace: Arc<Workspace>, root: &Path) -> Self {
        Self {
            // Each port's real adapter.
            document_store: Arc::new(JsonDocumentStore::of_the_repository_at(root)),
            store_lock: StoreLock::default(),
            workspace,
            held: HeldDocuments::starting_with_main(),
            offers: Offers::default(),
        }
    }

    /// The feature for tests, over a workspace built in memory, holding the empty document
    /// `main` too, with a store of its own that nobody else reads.
    pub fn in_memory(workspace: Arc<Workspace>) -> Self {
        Self::in_memory_with(workspace, &TestStore::default())
    }

    /// The same with the store `store`. A test gives it to a second core later, which then reads what the
    /// first one kept.
    pub fn in_memory_with(workspace: Arc<Workspace>, store: &TestStore) -> Self {
        Self {
            // Each port's in-memory double.
            document_store: Arc::clone(&store.0) as Arc<dyn DocumentStore>,
            store_lock: StoreLock::default(),
            workspace,
            held: HeldDocuments::starting_with_main(),
            offers: Offers::default(),
        }
    }
}

/// The store in memory behind the documents built by [`Documents::in_memory_with`]. A test shares it
/// between two cores, one after the other, as the file on the disk is shared by a core and the next.
#[derive(Default)]
pub struct TestStore(Arc<InMemoryDocumentStore>);

impl TestStore {
    /// How often the documents were written. A key that changes the text of a block and nothing that it is
    /// found again by leaves the number as it was.
    pub fn writes(&self) -> usize {
        self.0.writes()
    }
}
