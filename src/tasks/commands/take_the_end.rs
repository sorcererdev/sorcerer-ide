//! The `take_the_end` command of the tasks feature: gives a task that is over, once, to whoever writes its end in the notes.

use crate::tasks::internals::domain::task::{Task, TaskNumber};
use crate::tasks::main::Tasks;

/// The `take_the_end` command: `task`, if it is over, a block of the notes asks for it, nobody took its end before, and all
/// that happened before was followed. From then on its end counts as written.
///
/// Until what was announced before its end was followed (see `note_the_ends` and `changes_were_followed`) nobody can say all
/// that its agent changed, so nothing is given. That it can be taken is news of the task then.
///
/// It is taken before the writing. So no answer stands in the notes twice, and where it cannot be written it is still with
/// the task. One whose conversation is gone is given and is in no list any more: its block is given again, and a stop of it that
/// comes now is refused and not lost. Its agent changed nothing, so it waits for nothing.
pub fn take_the_end(tasks: &Tasks, task: TaskNumber) -> Option<Task> {
    tasks.shared.change(|held| held.take_the_end(task))
}
