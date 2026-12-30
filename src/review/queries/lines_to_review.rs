//! The `lines_to_review` query of the review feature: the lines of a file that no person has reviewed.

use crate::review::internals::domain::file_hunks::FileHunks;
use crate::review::internals::domain::hunk::Hunk;
use crate::review::main::Review;
use crate::workspace::{FilePath, LastChange};

/// The lines of a file that are to be marked, each counted from 1 in the text after `change`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkedLines {
    /// The last change to the file that is in them.
    pub change: LastChange,
    /// The first and the last new line of each hunk that has some, down the file.
    pub lines: Vec<(usize, usize)>,
    /// For each hunk with no new lines, the line that its old lines stood above.
    pub taken_out: Vec<usize>,
}

/// The `lines_to_review` query: which lines of `file` agents wrote and no person has reviewed, and where they only took
/// lines out.
///
/// With two lines in place of line 36 of version A it is `(36, 37)`. With `fn at` taken out, lines 28 to 31, it is no
/// line, and 28 as the place.
///
/// A query changes nothing and never calls a command.
pub fn lines_to_review(review: &Review, file: &FilePath) -> MarkedLines {
    let reviewed = review.held.locked();
    let hunks = reviewed.hunks_of(file);
    let hunks = hunks.map(FileHunks::to_review).unwrap_or_default();
    let (with_lines, with_none): (Vec<&Hunk>, Vec<&Hunk>) =
        hunks.iter().partition(|hunk| !hunk.new.is_empty());
    MarkedLines {
        change: reviewed.followed(file),
        lines: with_lines.into_iter().map(first_and_last).collect(),
        taken_out: with_none.into_iter().map(|hunk| hunk.first_line).collect(),
    }
}

fn first_and_last(hunk: &Hunk) -> (usize, usize) {
    (hunk.first_line, hunk.first_line + hunk.new.len() - 1)
}
