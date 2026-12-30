//! The `tasks_now` query of the tasks feature: what has become of each task.

use crate::tasks::internals::domain::task::Task;
use crate::tasks::main::Tasks;

/// The `tasks_now` query: every task as it is now, the oldest first: those at work, and the others of the 20 newest that
/// nobody forgot. One whose program is still being started is not in it yet.
///
/// A query changes nothing and never calls a command, so it can run while a command is running.
pub fn tasks_now(tasks: &Tasks) -> Vec<Task> {
    tasks.shared.now()
}
