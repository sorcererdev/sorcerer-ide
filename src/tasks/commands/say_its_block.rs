//! The `say_its_block` command of the tasks feature: a block of the person's notes asks for a task.

use crate::documents::BlockNumber;
use crate::tasks::internals::domain::refusal::TasksRefusal;
use crate::tasks::internals::domain::task::TaskNumber;
use crate::tasks::main::Tasks;

/// The `say_its_block` command: `block` of the person's notes asks for `task`, and whoever writes there what became of a
/// task writes it below that block.
///
/// It is said once the block shows that its agent is at work, and not before. Refused as `NoSuchTask` when there is none of
/// this number.
pub fn say_its_block(
    tasks: &Tasks,
    task: TaskNumber,
    block: BlockNumber,
) -> Result<(), TasksRefusal> {
    tasks.shared.change(|held| held.is_in_block(task, block))
}
