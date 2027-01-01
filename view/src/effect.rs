//! Effects: what the view asks the window for, beside painting its frame.

/// One thing only the window can do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Put this text on the system's clipboard: `time` after a copy of that word. Every copy, delete and
    /// change asks for this.
    ToClipboard(String),
    /// Read the system's clipboard, and give the view what it holds as one [`Input::Clipboard`]. A paste
    /// waits for it, and the keys pressed meanwhile wait behind that, so the answer must come, also when
    /// there is no text.
    ///
    /// [`Input::Clipboard`]: crate::input::Input::Clipboard
    ReadClipboard,
    CloseWindow,
    /// Paint in the color theme of this name, one of those that the window told, and say so with an [`Input::Notice`].
    ///
    /// [`Input::Notice`]: crate::input::Input::Notice
    PaintIn(String),
    /// Work out the colors of a long block, away from the keys, and give them to the view as one
    /// [`Input::Colored`]. Nothing waits for it: the block is shown meanwhile, in the colors it had. A
    /// later one for the same block takes the place of this one, which then needs no answer.
    ///
    /// The newest of each block must be answered. Answers may come in any order, as each says which text
    /// it is of. One that cannot be worked out is left without an answer. The block keeps the colors it
    /// has, and the view asks again only when its text changes.
    ///
    /// [`Input::Colored`]: crate::input::Input::Colored
    ColorBlock(ColorsOwed),
}

/// The colors that a block is still to get: those of `text`, which is block number `block` of `file` at
/// `version`, on the lines `lines`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColorsOwed {
    pub block: u64,
    pub version: String,
    pub file: String,
    /// The first and the last line of the block in its file, counted from 1. With `file` and `version` they
    /// say which text `text` is: a core that is started again may use a number and a version anew for
    /// another part of the same file.
    pub lines: (usize, usize),
    pub text: String,
}
