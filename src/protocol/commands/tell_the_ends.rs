//! The `tell_the_ends` command of the protocol feature: has the notes say what has become of the tasks, and tells the
//! connections that watch them.

use crate::notes::commands::write_answers::write_answers;
use crate::protocol::commands::pass_told_on::pass_told_on;
use crate::protocol::main::Protocol;

/// The `tell_the_ends` command: writes into the notes what has become of the tasks that were given there, and pushes that to
/// the connections that watch the notes.
///
/// It is called after each piece of news of the tasks, by the one thread that waits for it, before `push_tasks`. So a window
/// that hears that a task is over has the answer in the notes already.
pub fn tell_the_ends(protocol: &Protocol) {
    write_answers(&protocol.notes);
    pass_told_on(protocol);
}
