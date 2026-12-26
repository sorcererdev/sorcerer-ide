//! A position in the document's text.

/// A place in the text of one block: the block's number and a byte of its text, at the start of a
/// character or at the text's end. With version A of `fixed_clock.rs` as block 1, line 36 starts
/// at byte 1020 and its `time` at byte 1033.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Position {
    pub block: u64,
    pub byte: usize,
}
