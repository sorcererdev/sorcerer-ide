//! Builds the notes feature.
//!
//! [`Notes`] is the feature as its commands take it, as their first argument: the workspace that has the file of the
//! notes, the documents that a line of it is named in, and the tasks that a line becomes. It has no port of its own and
//! keeps nothing: all that there is to know is in that file and in the tasks. So there is one way to build it, for the
//! running core and for a test alike.

use std::sync::Arc;

use crate::documents::main::Documents;
use crate::tasks::main::Tasks;
use crate::workspace::main::Workspace;

pub struct Notes {
    /// The open files, of which the notes are one.
    pub(super) workspace: Arc<Workspace>,
    /// The documents, built over the same workspace.
    pub(super) documents: Arc<Documents>,
    /// The tasks, built over the same documents.
    pub(super) tasks: Arc<Tasks>,
}

impl Notes {
    /// The feature over the parts of a core.
    pub fn over(workspace: Arc<Workspace>, documents: Arc<Documents>, tasks: Arc<Tasks>) -> Self {
        Self {
            workspace,
            documents,
            tasks,
        }
    }
}
