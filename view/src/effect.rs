//! Effects: what the view asks the window for, beside painting its frame.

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
}
