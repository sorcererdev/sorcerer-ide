//! The `end_news` command of the tasks feature: nobody listens any more.

use crate::tasks::main::Tasks;

/// The `end_news` command: a `wait_for_news` that blocks returns, from any thread. What is new already is still given, and
/// after that it gives `None`.
pub fn end_news(tasks: &Tasks) {
    tasks.shared.end_news();
}
