//! The `take_the_end` command of the tasks feature: gives a task that is over, once, to whoever writes its end in the notes.

use crate::tasks::internals::domain::task::{Task, TaskNumber};
use crate::tasks::main::Tasks;

/// The `take_the_end` command: `task`, if it is over, a block of the notes asks for it, and nobody took its end before. From
/// then on its end counts as written.
///
/// It is taken before the writing. So no answer stands in the notes twice, and where it cannot be written it is still with
/// the task.
pub fn take_the_end(tasks: &Tasks, task: TaskNumber) -> Option<Task> {
    tasks.shared.change(|held| held.take_the_end(task))
}
