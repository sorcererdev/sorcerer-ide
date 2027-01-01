//! Builds the notes feature.
//!
//! [`Notes`] is the feature as its commands take it, as their first argument: the workspace that has the files of the
//! blocks, the documents that show them, the tasks that a question becomes, and the review of what those change. It has no
//! port of its own and
//! keeps nothing but a lock: all that there is to know is in those. So there is one way to build it, for the
//! running core and for a test alike.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::documents::main::Documents;
use crate::review::main::Review;
use crate::tasks::main::Tasks;
use crate::workspace::main::Workspace;

pub struct Notes {
    /// The open files, of which those of the blocks are some.
    pub(super) workspace: Arc<Workspace>,
    /// The documents, built over the same workspace.
    pub(super) documents: Arc<Documents>,
    /// The tasks, built over the same documents.
    pub(super) tasks: Arc<Tasks>,
    /// What agents changed, which says what the one of a task did.
    pub(super) review: Arc<Review>,
    /// Held while the notes are opened, or a block of them is made, given or answered.
    changing: Mutex<()>,
}

impl Notes {
    /// The feature over the parts of a core. A core has one of them, as its lock is what keeps two changes of the notes
    /// apart.
    pub fn over(
        workspace: Arc<Workspace>,
        documents: Arc<Documents>,
        tasks: Arc<Tasks>,
        review: Arc<Review>,
    ) -> Self {
        Self {
            workspace,
            documents,
            tasks,
            review,
            changing: Mutex::new(()),
        }
    }

    /// Waits until no other change of the notes runs, and keeps others out while the guard is held. It is taken before every
    /// other lock. A panic in another change leaves nothing half done here, as the lock guards no value.
    pub(super) fn one_at_a_time(&self) -> MutexGuard<'_, ()> {
        self.changing.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
