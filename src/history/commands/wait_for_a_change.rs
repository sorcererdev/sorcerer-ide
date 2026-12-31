//! The `wait_for_a_change` command of the history feature: for the one thread that records.

use crate::history::main::History;

/// A change is in line and is to be tried now, by `record_the_next`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChangeWaits;

/// The `wait_for_a_change` command: blocks until a change is in line and the wait after a try that failed is over.
///
/// `None` says that there is nothing more to do: once `end_recording` was called and the line is empty, or 5 seconds after
/// that call whatever is still in line, or once the store is given up until the core starts again.
///
/// It is for one caller, as it forgets how long to wait once it has waited.
pub fn wait_for_a_change(history: &History) -> Option<ChangeWaits> {
    history.line.wait_until_one_is_due(history.clock.now());
    let has_one = history.line.has_one_to_try(history.clock.now());
    has_one.then_some(ChangeWaits)
}
