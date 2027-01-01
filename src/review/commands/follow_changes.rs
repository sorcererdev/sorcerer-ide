//! The `follow_changes` command of the review feature: takes the hunks of each file through the changes that were announced.

use std::collections::BTreeSet;

use crate::review::internals::domain::held_review::Reviewed;
use crate::review::main::Review;
use crate::review::queries::to_review::about;
use crate::workspace::queries::changes_after::{ChangesAfterRequest, changes_after};
use crate::workspace::{Author, ChangeMade, Event, FilePath};

/// The `follow_changes` command: takes the hunks of each file through `events`, in order, as `workspace` announced
/// them, and notes the files that agents made, deleted and renamed.
///
/// It gives the files whose lines to review are to be told anew: each one that changed, was made, deleted or renamed,
/// and had something to review before that or has it now. A key in a file that no agent changed gives none, and one that
/// reviews the last line of a file gives that file. Where an agent renamed a file the path that it left is among them,
/// with nothing to review: whoever shows its folder is to know that it went.
///
/// A change that a file's hunks went through before is passed over, as a command may have caught them up. Where one
/// before it is missing, the workspace is asked for all that came since. A file that somebody made, deleted or renamed
/// is as the event says, whatever it was caught up to: what came after that comes in the events after it.
///
/// The editor's own files, such as the notes, are passed over: nothing in them is ever to review.
///
/// What is to review in a file that was saved is noted here, to be kept: by the time `keep_review` runs the workspace may
/// be closed, as when a person saves and stops the core, and then it does not say any more what is saved.
pub fn follow_changes(review: &Review, events: &[Event]) -> BTreeSet<FilePath> {
    let mut reviewed = review.held.locked();
    let mut to_be_told = BTreeSet::new();
    for event in events.iter().filter(|event| !is_of_the_editors_own(event)) {
        let files = files_whose_lines_change(event);
        let had_a_row = |file: &&FilePath| reviewed.has_a_row_for(file);
        to_be_told.extend(files.iter().copied().filter(had_a_row).cloned());
        follow_one(review, &mut reviewed, event);
        let has_a_row = |file: &&FilePath| reviewed.has_a_row_for(file);
        to_be_told.extend(files.iter().copied().filter(has_a_row).cloned());
        to_be_told.extend(path_left_by_an_agent(event).cloned());
    }
    to_be_told
}

/// The path that a file had before an agent renamed it.
fn path_left_by_an_agent(event: &Event) -> Option<&FilePath> {
    match event {
        Event::FileRenamed {
            from,
            author: Author::Session(_),
            ..
        } => Some(from),
        _ => None,
    }
}

/// The files whose lines to review may be others after `event`.
fn files_whose_lines_change(event: &Event) -> Vec<&FilePath> {
    match event {
        Event::FileChanged { file, .. }
        | Event::FileCreated { file, .. }
        | Event::FileDeleted { file, .. } => vec![file],
        Event::FileRenamed { from, to, .. } => vec![from, to],
        Event::FileSaved { .. } | Event::FileUnreadable { .. } | Event::FileSettled { .. } => {
            Vec::new()
        }
    }
}

/// Whether `event` is of the editor's own files alone, such as an answer that an agent wrote into the notes. It is there to
/// be read, and nobody has to accept it.
fn is_of_the_editors_own(event: &Event) -> bool {
    let files = files_whose_lines_change(event);
    !files.is_empty() && files.iter().all(|file| file.is_the_editors_own())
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
        Event::FileRenamed {
            from, to, author, ..
        } => reviewed.renamed(from, to, *author, about),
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
