//! Builds the documents feature: with its real adapters when the core runs, or with
//! in-memory doubles for tests.
//!
//! [`Documents`] is the feature as its commands and queries take it, as their first
//! argument: the workspace its blocks' files are read from, and the documents behind the
//! feature's own lock. The two ways of building it are the same in this part, as the feature has
//! no port yet: part 4 adds the store that keeps the blocks between runs of the core, and then
//! the program's `main.rs` calls [`Documents::real`] and a test calls [`Documents::in_memory`].
//! This is the only file of the feature that names an adapter.

use std::sync::Arc;

use crate::documents::internals::domain::held_documents::HeldDocuments;
use crate::workspace::main::Workspace;

pub struct Documents {
    /// The workspace that holds the blocks' files. Every text is read from it, never kept here.
    pub(super) workspace: Arc<Workspace>,
    /// Every document opened, by name, and what waits to be told of them.
    pub(super) held: HeldDocuments,
}

impl Documents {
    /// The feature as the running core uses it, over the core's `workspace`, holding one empty
    /// document, `main`, so that `document` and `add` work on a fresh core.
    pub fn real(workspace: Arc<Workspace>) -> Self {
        Self {
            workspace,
            held: HeldDocuments::starting_with_main(),
        }
    }

    /// The feature for tests, over a workspace built in memory, holding the empty document
    /// `main` too. In this part it is the same as [`Documents::real`]: there is no port to fill
    /// with a double.
    pub fn in_memory(workspace: Arc<Workspace>) -> Self {
        Self {
            workspace,
            held: HeldDocuments::starting_with_main(),
        }
    }
}
