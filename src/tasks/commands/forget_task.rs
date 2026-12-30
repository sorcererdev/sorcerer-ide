//! The `forget_task` command of the tasks feature: a person is done with a task.

use crate::tasks::internals::domain::refusal::TasksRefusal;
use crate::tasks::internals::domain::task::TaskNumber;
use crate::tasks::main::Tasks;

/// The `forget_task` command: `task` is in no list any more. What its agent changed stays to review, under the name of the
/// task.
///
/// Refused as `StillWorking` before it is over, and as `NoSuchTask` when there is none of this number.
pub fn forget_task(tasks: &Tasks, task: TaskNumber) -> Result<(), TasksRefusal> {
    tasks.shared.change(|held| held.forget(task))
}
