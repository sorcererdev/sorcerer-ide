//! The `wait_for_a_new_reading` command of the definitions feature: has the repository read once more, and waits for the
//! end of that.

use crate::definitions::main::Definitions;

/// The `wait_for_a_new_reading` command: asks for a reading, and blocks until one that began after that has ended. So a
/// search finds from then on what was written before. It is for an agent, which looks for what it has just written; no
/// window and no key waits like this.
///
/// A reading that was refused has ended too, and so has one that panicked. It returns at once when readings have ended, and
/// never while a thread is missing that calls `wait_for_a_reading` in turn.
pub fn wait_for_a_new_reading(definitions: &Definitions) {
    definitions.list.wait_for_a_new_reading();
}
