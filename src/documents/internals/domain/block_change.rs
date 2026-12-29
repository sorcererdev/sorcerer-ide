//! What one change to a file did to a block of it.

use std::ops::Range;

use crate::kernel::hash::Version;
use crate::workspace::{Author, ChangeNumber};

use super::block::BlockNumber;

use super::finding::FindingNumber;

/// One edit inside a block: `text` in place of the bytes `range`, which are counted from the
/// block's first byte, in the block's text as the edits before it left that.
///
/// `(` put in version A of `fixed_clock.rs` at byte 1,037 is `1037..1037` in a block of the whole
/// file, and `51..51` in the block of `now`, which starts at byte 986.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockEdit {
    pub range: Range<usize>,
    pub text: String,
}

impl BlockEdit {
    /// Where `range`, measured in the block's text before this edit, is after it, or `None` when the
    /// edit took one of its bytes or put text strictly inside it.
    ///
    /// Text put exactly at the start or the end of `range` is outside it. A range with no bytes is a
    /// point, which is never touched: text put there goes before it, and where its byte is gone it
    /// goes behind what came in its place. So after `"("` at `51..51` the point 51 is 52, `40..51` is
    /// where it was, and `50..52` is touched.
    pub fn moves(&self, range: &Range<usize>) -> Option<Range<usize>> {
        let moved_on = |at: usize| at - self.range.end + self.range.start + self.text.len();
        if range.is_empty() {
            let at = match range.start {
                point if point < self.range.start => point,
                point => moved_on(point.max(self.range.end)),
            };
            return Some(at..at);
        }
        if self.range.end <= range.start {
            return Some(moved_on(range.start)..moved_on(range.end));
        }
        (range.end <= self.range.start).then(|| range.clone())
    }

    /// The same, but where a point is just where the bytes that this edit replaces begin it stays there. The
    /// byte before it is kept, and the ones after it are not. So with `"("` in place of `51..53` the point 51
    /// is 51, and 53 is 52.
    pub fn moves_beside_what_is_kept(&self, range: &Range<usize>) -> Option<Range<usize>> {
        let replaces_what_is_behind_it =
            range.is_empty() && !self.range.is_empty() && self.range.start == range.start;
        if replaces_what_is_behind_it {
            return Some(range.clone());
        }
        self.moves(range)
    }
}

/// What one change to its file did to a block. `edits`, applied in order to the block's text
/// at version `old`, give its text at version `new`.
///
/// Whoever keeps a copy of the block compares `old` with the version of the copy first. A copy just
/// read may hold changes that are told only later, and their edits must not be applied to it again.
///
/// There is one for every change to the file, wherever it was made. An agent that renames `at`
/// touches nothing in the block of `now`, so `edits` is empty; but the file has another version,
/// which the next edit of the block must name, and the block may be on other lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockChange {
    pub block: BlockNumber,
    /// The number of the change among those of the file.
    pub number: ChangeNumber,
    /// The file's version before the change.
    pub old: Version,
    /// The file's version after it.
    pub new: Version,
    /// The last finding that the block had gone through when the change reached it. The ranges of `edits`
    /// are counted in the block as that finding left it.
    pub finding: FindingNumber,
    pub author: Author,
    /// The parts of the change that are inside the block, in order.
    pub edits: Vec<BlockEdit>,
    /// The block's first and last line after the change, counted from 1, both included.
    pub lines: (usize, usize),
}
