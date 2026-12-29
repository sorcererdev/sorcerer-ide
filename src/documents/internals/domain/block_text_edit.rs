//! What is typed in a block, as a window sends it, and the same as an edit of the block's file.

use std::ops::Range;

use crate::kernel::hex_start::HexStart;
use crate::workspace::{LastChange, TextEdit};

use super::block::BlockNumber;

use super::finding::FindingNumber;

/// One edit in a block: `text` in place of the bytes `range` of the block's text, as it was when its
/// file was at `version`.
///
/// `(` typed after `time` in the block of `now` of version A is `51..51` at `5613ed51`. The block
/// starts at byte 986 there, so it is the point 1,037 of the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockTextEdit {
    pub block: BlockNumber,
    /// The file's version that the block's text was read in.
    pub version: HexStart,
    /// The last change that text held, as `BlockNow` gave it. It is always named, as a file may have had
    /// `version` more than once, with the block elsewhere each time.
    pub last_change: LastChange,
    /// The last finding that the block had gone through, as `BlockNow` gave it. A finding moves the edges of
    /// a block and changes no text, so neither the version nor the change tells the two apart.
    pub finding: FindingNumber,
    /// Counted from the block's first byte.
    pub range: Range<usize>,
    pub text: String,
}

/// An edit of a file, and the block it was typed in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditInFile {
    pub block: BlockNumber,
    pub edit: TextEdit,
}
