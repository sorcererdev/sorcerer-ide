//! The `end_told` command of the documents feature: nobody passes on any more what the calls of agents tell.

use crate::documents::main::Documents;

/// The `end_told` command: a `wait_for_told` that blocks returns, from any thread, and each later one returns at once. The
/// documents themselves go on as before.
pub fn end_told(documents: &Documents) {
    documents.held.end_the_waiting();
}
