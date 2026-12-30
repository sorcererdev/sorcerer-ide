//! The `follow_changes` command of the review feature: takes the hunks of each file through the changes that were announced.

use crate::review::internals::domain::held_review::Reviewed;
use crate::review::main::Review;
use crate::review::queries::to_review::about;
use crate::workspace::queries::changes_after::{ChangesAfterRequest, changes_after};
use crate::workspace::{ChangeMade, Event, FilePath};

/// The `follow_changes` command: takes the hunks of each file through `events`, in order, as `workspace` announced
/// them, and notes the files that agents made, deleted and renamed.
///
/// A change that a file's hunks went through before is passed over, as a command may have caught them up. Where one
/// before it is missing, the workspace is asked for all that came since. A file that somebody made, deleted or renamed
/// is as the event says, whatever it was caught up to: what came after that comes in the events after it.
///
/// What is to review in a file that was saved is noted here, to be kept: by the time `keep_review` runs the workspace may
/// be closed, as when a person saves and stops the core, and then it does not say any more what is saved.
pub fn follow_changes(review: &Review, events: &[Event]) {
    let mut reviewed = review.held.locked();
    for event in events {
        follow_one(review, &mut reviewed, event);
    }
}

fn follow_one(review: &Review, reviewed: &mut Reviewed, event: &Event) {
    let about = |agent| about(review, agent);
    match event {
        Event::FileChanged { .. } => {
            let (file, change) = ChangeMade::told_by(event).expect("it tells of a change");
            let changes = with_those_missing(review, reviewed, file, change);
            reviewed.follow(file, &changes, about);
        }
        Event::FileCreated {
            file,
            text,
            last_change,
            author,
            ..
        } => reviewed.made(file, text, *last_change, *author, about),
        Event::FileDeleted {
            file, text, author, ..
        } => reviewed.deleted(file, text, *author, about),
        Event::FileRenamed { from, to, author } => reviewed.renamed(from, to, *author, about),
        Event::FileSaved { file, .. } => reviewed.keep([file.clone()]),
        Event::FileUnreadable { .. } | Event::FileSettled { .. } => {}
    }
}

/// `change`, or it and every other change to `file` that the hunks did not go through, when one before it is missing.
fn with_those_missing(
    review: &Review,
    reviewed: &Reviewed,
    file: &FilePath,
    change: ChangeMade,
) -> Vec<ChangeMade> {
    let followed = reviewed.followed(file);
    if change.number <= followed.next() {
        return vec![change];
    }
    let request = ChangesAfterRequest {
        file: file.clone(),
        after: followed,
    };
    match changes_after(&review.workspace, &request) {
        Ok(since) if since.last_change.holds(change.number) && !since.changes.is_empty() => {
            since.changes
        }
        _ => vec![change],
    }
}
