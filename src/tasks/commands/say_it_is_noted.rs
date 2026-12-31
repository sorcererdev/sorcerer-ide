//! The `say_it_is_noted` command of the tasks feature: a line of the person's notes has the number of a task now.

use crate::tasks::internals::domain::refusal::TasksRefusal;
use crate::tasks::internals::domain::task::TaskNumber;
use crate::tasks::main::Tasks;

/// The `say_it_is_noted` command: `task` stands in the person's notes from now on, and whoever writes there what became of
/// a task writes it for this one.
///
/// It is said once the number is in the line, and not before: until then a line with that number is of an earlier run of the
/// core. Refused as `NoSuchTask` when there is none of this number.
pub fn say_it_is_noted(tasks: &Tasks, task: TaskNumber) -> Result<(), TasksRefusal> {
    tasks.shared.change(|held| held.was_noted(task))
}
