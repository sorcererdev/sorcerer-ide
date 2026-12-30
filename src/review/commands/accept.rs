//! The `accept` command of the review feature: marks hunks as reviewed.

use std::collections::BTreeSet;

use crate::review::commands::keep_review::keep_review;
use crate::review::internals::domain::held_review::Reviewed;
use crate::review::internals::domain::row::{Decided, RowSeen};
use crate::review::main::Review;
use crate::review::queries::to_review::catch_up;
use crate::workspace::FilePath;

/// The `accept` command: the hunks of `rows` are reviewed from now on, as a person has read them and agrees.
///
/// No text changes, so it is no step of the history and an undo does not take it back. A row that is not what the person
/// has read any more is left as it is and named in `changed`: an agent has changed one of its hunks since, or somebody
/// has accepted it. Another hunk that came into the same definition since is no part of the row, and stays to review.
///
/// It is kept at once, so the next core does not list the rows again.
pub fn accept(review: &Review, rows: &[RowSeen]) -> Decided {
    let decided = take_out(review, rows);
    keep_review(review);
    decided
}

fn take_out(review: &Review, rows: &[RowSeen]) -> Decided {
    let mut reviewed = review.held.locked();
    let decided = still_as_seen(review, &mut reviewed, rows);
    for row in &decided.done {
        reviewed.accept(row);
    }
    decided
}

/// `rows`, those that still are what a person has read apart from those that are not, once each of their files is caught
/// up with. A row of a file that cannot be read counts as changed.
pub(in crate::review) fn still_as_seen(
    review: &Review,
    reviewed: &mut Reviewed,
    rows: &[RowSeen],
) -> Decided {
    let files: BTreeSet<&FilePath> = rows.iter().map(|row| &row.file).collect();
    let is_caught_up = |file: &&FilePath| catch_up(review, reviewed, file).is_ok();
    // Every file before the first row is looked at: a file that is caught up with for its second row could bring a change
    // into the first, which has been compared by then.
    let caught_up: BTreeSet<&FilePath> = files.into_iter().filter(is_caught_up).collect();
    let is_known = |row: &RowSeen| {
        let what = reviewed.what_is(row);
        what.is_some_and(|what| !what.is_of_the_text() || caught_up.contains(&row.file))
    };
    let (done, changed) = rows.iter().cloned().partition(is_known);
    Decided { done, changed }
}
