//! The `stop_every_task` command of the tasks feature: no program is left when the core ends.

use crate::agents::commands::stop_program::stop_program;
use crate::tasks::main::Tasks;

/// The `stop_every_task` command: stops every task at once, and returns when the last program is gone. That takes 2 seconds
/// for one that does not end when it is told to, as it is killed then.
///
/// From now on `give_task` is refused as `Closing`. One that is starting its program while this is called has it stopped
/// too, and this waits for that.
pub fn stop_every_task(tasks: &Tasks) {
    let to_stop = tasks.shared.change(|held| held.stop_all());
    for (program, how) in to_stop {
        stop_program(&program, how);
    }
    tasks.shared.wait_until_none_is_at_work();
}
