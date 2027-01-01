//! The `stop_task` command of the tasks feature: a person stops an agent.

use crate::agents::commands::stop_program::stop_program;
use crate::tasks::internals::domain::refusal::TasksRefusal;
use crate::tasks::internals::domain::task::TaskNumber;
use crate::tasks::main::Tasks;

/// The `stop_task` command: the agent of `task` ends its turn. The task is `Stopping` until its program is gone, which can
/// take 4 seconds, and then `Stopped`, however the program ended. What it changed stays.
///
/// To stop it again is harmless, and one that is over stays as it is. But one whose conversation is gone, and whose block is
/// to be given again for that, is `Stopped` and is not given again. Refused as `NoSuchTask` when there is none of this
/// number.
pub fn stop_task(tasks: &Tasks, task: TaskNumber) -> Result<(), TasksRefusal> {
    let to_stop = tasks.shared.change(|held| held.stop(task))?;
    if let Some((program, how)) = to_stop {
        stop_program(&program, how);
    }
    Ok(())
}
