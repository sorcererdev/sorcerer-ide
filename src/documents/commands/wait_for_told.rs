//! The `wait_for_told` command of the documents feature: for the one thread that passes on what the calls of agents tell.

use crate::documents::main::Documents;

/// The `wait_for_told` command: blocks until an agent's call has changed a list that nobody was told of yet. `None` once
/// `end_told` was called.
///
/// A window's own request is passed on by the thread that answers it, and a change of a file by the thread that has the
/// documents follow it. An agent's `add_blocks` and `remove_blocks` come by neither way, so one thread waits for them
/// here. Whoever calls it calls `tell` next: until then it returns at once. For two calls of agents in a row one `tell` is
/// enough, and where another thread has told of them by then it goes on waiting.
pub fn wait_for_told(documents: &Documents) -> Option<()> {
    documents.held.wait_for_an_agents_change()
}
