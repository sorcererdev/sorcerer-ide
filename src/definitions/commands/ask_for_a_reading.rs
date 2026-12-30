//! The `ask_for_a_reading` command of the definitions feature: has the repository read once more.

use crate::definitions::main::Definitions;

/// The `ask_for_a_reading` command: has the repository read once more, and does not wait for it. Two that ask before the
/// reading begins get one, and one that asks while it runs gets another after it.
pub fn ask_for_a_reading(definitions: &Definitions) {
    definitions.list.ask_for_a_reading();
}
