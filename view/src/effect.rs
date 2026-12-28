//! Effects: what the view asks the window for, beside painting its frame.

use std::ops::Range;

/// One thing only the window can do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Put this text on the system's clipboard: `time` after a copy of that word to the register
    /// `+`.
    ToClipboard(String),
    /// Read the system's clipboard, and give the view what it holds as one [`Input::Clipboard`]. A paste
    /// waits for it, and the keys pressed meanwhile wait behind that, so the answer must come, also when
    /// there is no text.
    ///
    /// [`Input::Clipboard`]: crate::input::Input::Clipboard
    ReadClipboard,
    CloseWindow,
    /// Work out the colours of a long block, away from the keys, and give them to the view as one
    /// [`Input::Coloured`]. Nothing waits for it: the block is shown meanwhile, in the colours it had. A
    /// later one for the same block takes the place of this one, which then needs no answer.
    ///
    /// The newest of each block must be answered, and the answers must come in the order they were asked
    /// for: a core that is started again may use a number and a version anew, and only the order then says
    /// which answer is of the text shown now. One that cannot be worked out is left without an answer. The
    /// block keeps the colours it has, and the view asks again only when its text changes.
    ///
    /// [`Input::Coloured`]: crate::input::Input::Coloured
    ColourBlock(ColoursOwed),
}

/// The colours that a block is still to get: those of `text`, which is block number `block` of `file` at
/// `version`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColoursOwed {
    pub block: u64,
    pub version: String,
    pub file: String,
    pub text: String,
    /// The bytes that were replaced since the last colours that a colourer gave for the block, in the text
    /// that it gave them for. All that has changed since lies in this one stretch: with a letter typed at
    /// the byte 20 and another at 10, it is `10..20`. A block that never had such colours has `0..0`. A
    /// colourer that keeps a syntax tree can go on from it.
    pub replaced: Range<usize>,
    /// How many bytes of `text` are in the place of `replaced`: 12 in that example, and all of them for a
    /// block that never had such colours.
    pub new_length: usize,
}
