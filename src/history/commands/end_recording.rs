//! The `end_recording` command of the history feature: nothing more comes, and what is in line is still kept.

use crate::history::commands::end_the_round::end_the_round;
use crate::history::main::History;

/// The `end_recording` command: the core is to end. What the last round of looks found goes in line, and a
/// `wait_for_a_change` that blocks goes on, from any thread. It gives the changes that are in line until none is left, for 5
/// seconds at most, and then `None`. So the save just before the end is kept, and a store that is in use holds up no core
/// for longer.
///
/// It is called once the last event was followed.
pub fn end_recording(history: &History) {
    end_the_round(history);
    history.line.end(history.clock.now());
}
