//! What one change to a file did to a block of it.

use std::ops::Range;

use crate::kernel::hash::Version;
use crate::workspace::{Author, ChangeNumber};

use super::block::BlockNumber;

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
    pub author: Author,
    /// The parts of the change that are inside the block, in order.
    pub edits: Vec<BlockEdit>,
    /// The block's first and last line after the change, counted from 1, both included.
    pub lines: (usize, usize),
}
