//! The `keep_review` command of the review feature: what is to review is kept for the next core.

use std::collections::BTreeSet;

use crate::review::internals::domain::held_review::Reviewed;
use crate::review::main::Review;
use crate::workspace::FilePath;
use crate::workspace::queries::changes_after::{ChangesAfterRequest, changes_after};
use crate::workspace::queries::held_unsaved::held_unsaved;

/// The `keep_review` command: notes what is to review in each file that has no unsaved edits, and writes it for the next
/// core. `accept` ends with it. The core that serves calls it after each event that was followed, and after each look at
/// the disk, as another program may have written the very text that is held, and no event says so.
///
/// Of a file with unsaved edits, what was noted with its saved text stays. The next core finds that text, and so does
/// whoever discards the edits: `follow_changes` gives the file those hunks again then.
///
/// So once line 36 that an agent wrote is saved it is kept, and an agent's line 40 that nobody saved is not: it goes with
/// the core, as its text does.
///
/// Nothing is written when it says what was written last, nor before `restore_review` has read the store. The review's
/// lock is free when the store is written, so nobody who asks waits for the disk.
pub fn keep_review(review: &Review) {
    note_what_is_saved(review);
    review.store_lock.once_read(|| {
        let to_be_kept = review.held.locked().to_be_kept();
        review.review_store.keep(&to_be_kept);
    });
}

fn note_what_is_saved(review: &Review) {
    let mut reviewed = review.held.locked();
    let paths = reviewed.paths_to_keep().into_iter();
    let saved = paths.filter(|file| {
        !has_unsaved_edits(review, file) && is_followed_to_the_text_now(review, &reviewed, file)
    });
    let saved: BTreeSet<FilePath> = saved.collect();
    reviewed.keep(saved);
}

/// Whether `file` has edits that are not saved. A workspace that is closed does not say, and what was noted stays then.
fn has_unsaved_edits(review: &Review, file: &FilePath) -> bool {
    held_unsaved(&review.workspace, file).unwrap_or(true)
}

/// Whether the hunks of `file` are in the text that it has now. If they are not, a change waits to be followed, and that
/// may be the discard of the very edits that the hunks are in.
fn is_followed_to_the_text_now(review: &Review, reviewed: &Reviewed, file: &FilePath) -> bool {
    let Some(hunks) = reviewed.hunks_of(file).filter(|it| !it.held().is_empty()) else {
        return true;
    };
    let request = ChangesAfterRequest {
        file: file.clone(),
        after: hunks.followed(),
    };
    let now = changes_after(&review.workspace, &request);
    now.is_ok_and(|now| now.version == hunks.text().version())
}
