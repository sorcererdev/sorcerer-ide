//! The `news_due` query of the tasks feature: when the next news of the tasks is to be told.

use crate::tasks::main::Tasks;

pub use crate::tasks::internals::domain::pace::NewsDue;

/// The `news_due` query: whether `wait_for_news` has something to give, and when it does.
///
/// News comes 100 ms after the news before at the earliest, as an agent that writes has some with each word. That a task is over,
/// or that the changes of one that is over were followed, is due at once.
///
/// A query changes nothing and never calls a command, so it can run while a command is running.
pub fn news_due(tasks: &Tasks) -> NewsDue {
    let now = tasks.clock.now();
    tasks.shared.news_due(now, tasks.news_apart)
}
