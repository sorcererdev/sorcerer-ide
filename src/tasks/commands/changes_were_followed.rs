//! The `changes_were_followed` command of the tasks feature: what was announced until some moment was followed.

use crate::tasks::main::Tasks;
use crate::workspace::EventsAnnounced;

/// The `changes_were_followed` command: the documents and the review have followed the first `up_to` events of this run.
///
/// The thread that has them follow calls it after each turn. An end that waited for that can be taken from then on
/// (`take_the_end`), and that is news of its task: `wait_for_news` gives it.
pub fn changes_were_followed(tasks: &Tasks, up_to: EventsAnnounced) {
    tasks.shared.change(|held| held.were_followed(up_to));
}
