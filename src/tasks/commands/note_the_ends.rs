//! The `note_the_ends` command of the tasks feature: notes after how many events each task ended.

use crate::tasks::main::Tasks;
use crate::workspace::EventsAnnounced;

/// The `note_the_ends` command: each task that is over, and for which that was not noted yet, ended before or at the event
/// `announced`, the last one until now. All that its agent changed is among those.
///
/// Its end can be taken once so many were followed (`changes_were_followed`). What is announced after this holds nothing up,
/// so a person who types on does not keep an end away.
pub fn note_the_ends(tasks: &Tasks, announced: EventsAnnounced) {
    tasks.shared.change(|held| held.note_the_ends(announced));
}
