//! The `hunks_of_file` query of the review feature: the hunks of a file that no person has reviewed.

use crate::review::internals::domain::file_hunks::FileHunks;
use crate::review::internals::domain::hunk::Hunk;
use crate::review::main::Review;
use crate::workspace::FilePath;

/// The `hunks_of_file` query: the hunks of `file`, down the file, as they are after the last change that was followed.
///
/// An agent put two lines in place of line 36 of version A: that is one hunk, with those two as its new lines and
/// `        self.time` as its old one. A file that no agent changed has none.
///
/// A query changes nothing and never calls a command.
pub fn hunks_of_file(review: &Review, file: &FilePath) -> Vec<Hunk> {
    let reviewed = review.held.locked();
    let hunks = reviewed.hunks_of(file);
    hunks.map(FileHunks::to_review).unwrap_or_default()
}
