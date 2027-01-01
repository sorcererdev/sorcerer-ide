//! The `restore_review` command of the review feature: puts back what was to review when the last core ended.

use crate::kernel::text::Text;
use crate::review::commands::keep_review::keep_review;
use crate::review::internals::domain::held_review::Reviewed;
use crate::review::internals::domain::kept_review::KeptReview;
use crate::review::main::Review;
use crate::workspace::commands::hold_file::hold_file;
use crate::workspace::queries::file_text::file_text;
use crate::workspace::{FilePath, Refusal};

/// The `restore_review` command: puts back what was to review when the last core ended. The core that serves calls it once,
/// before anybody can reach it, and no other program calls it. From then on every change is kept; until then nothing is
/// written.
///
/// 1. Read the store. What cannot be read is set aside, and nothing is to review. The store of a newer core is left where
///    it is, and then nothing is kept in this run.
/// 2. This run has the next number, so its session 1 is another agent than session 1 of the last one.
/// 3. Have the workspace hold each file, also one that is not there now, so that its changes are announced.
/// 4. Take the difference between the text that the hunks were kept with and the one there is now as a change of the disk.
///    It reviews nothing: where it touches a hunk it becomes part of it. The hunks of a file that is gone wait.
/// 5. Keep what was found.
///
/// With line 36 to review and a line put in at the top while no core ran, it is line 37 that is to review.
///
/// A second call does nothing. It is refused only when the workspace is closed, and then nothing is ever written.
pub fn restore_review(review: &Review) -> Result<(), Refusal> {
    review.store_lock.read_once(|| {
        if let Some(kept) = review.review_store.kept() {
            put_back(review, kept)?;
        }
        Ok::<(), Refusal>(())
    })?;
    keep_review(review);
    Ok(())
}

fn put_back(review: &Review, mut kept: KeptReview) -> Result<(), Refusal> {
    // An older core listed the answers in the notes too.
    kept.paths.retain(|file, _| !file.is_the_editors_own());
    let files: Vec<FilePath> = kept.paths.keys().cloned().collect();
    for file in &files {
        hold_file(&review.workspace, file)?;
    }
    let mut reviewed = Reviewed::after_the_run_of(kept);
    for file in &files {
        // One that cannot be read now is found once the disk brings it back.
        if let Ok(now) = file_text(&review.workspace, file) {
            reviewed.found(file, &Text::new(&now.text), now.last_change);
        }
    }
    *review.held.locked() = reviewed;
    Ok(())
}
