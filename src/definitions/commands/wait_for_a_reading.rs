//! The `wait_for_a_reading` command of the definitions feature: for the one thread that reads the repository.

use crate::definitions::internals::domain::shared_list::ReadingDue;
use crate::definitions::main::Definitions;

/// The `wait_for_a_reading` command: blocks until somebody asked for a reading, and takes that on. The first is due from
/// the start. `None` once `end_readings` was called.
///
/// Whoever calls it does the reading next, with `read_the_repository`.
pub fn wait_for_a_reading(definitions: &Definitions) -> Option<ReadingDue> {
    definitions.list.wait_for_a_reading()
}
