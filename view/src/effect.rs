//! Effects: what the view asks the window for, beside painting its frame.

/// One thing only the window can do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Put this text on the system's clipboard: `time` after a copy of that word to the register
    /// `+`.
    ToClipboard(String),
    CloseWindow,
}
