//! The `wait_for_news` command of the tasks feature: for the one thread that tells the windows of the tasks.

use crate::tasks::internals::domain::task::Task;
use crate::tasks::main::Tasks;

/// The `wait_for_news` command: every task as it is now, the oldest first, once that is other than what this gave the last
/// time, and is due by [`news_due`](crate::tasks::queries::news_due::news_due). It blocks until then. Many changes between two
/// calls are one piece of news, and a change that was taken back is none. `None` once `end_news` was called and all was
/// given.
///
/// It is for one caller, as it keeps in mind what it gave.
pub fn wait_for_news(tasks: &Tasks) -> Option<Vec<Task>> {
    let now = || tasks.clock.now();
    tasks.shared.wait_for_news(now, tasks.news_apart)
}
