//! The `end_readings` command of the definitions feature: nobody reads the repository any more.

use crate::definitions::main::Definitions;

/// The `end_readings` command: a `wait_for_a_reading` that blocks returns, from any thread, and a reading that runs ends at
/// its next 256 files. What was read can still be found.
pub fn end_readings(definitions: &Definitions) {
    definitions.list.end_readings();
}
