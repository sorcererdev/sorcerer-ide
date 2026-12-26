//! Edits and changes: how one text becomes the next. An edit replaces one range; a change is the
//! edits, in order, that take one text to the next.

use std::ops::Range;

use super::hash::Version;
use super::text::TextError;

/// One step from a text to the next: a range replaced by new text, and how we know it.
///
/// In the example file of the kernel design, typing `5` after the first `4.2` is
/// `Exact { range: 209..209, text: "5" }`. A diff that found the same insert gives a `Guessed`
/// edit, which also names the range that was diffed. Pasting back the first test after cutting
/// it is a `Moved` edit: "insert at 150 the bytes 70 to 149 of version A".
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    /// Seen as it happened: typing, or a tool that named the range.
    Exact { range: Range<usize>, text: String },
    /// Worked out by a diff. `diffed` is the range that was diffed, in the change's old text.
    Guessed {
        range: Range<usize>,
        text: String,
        diffed: Range<usize>,
    },
    /// Insert at `at` the bytes `bytes` of version `from`; `text` is those bytes.
    Moved {
        at: usize,
        text: String,
        from: Version,
        bytes: Range<usize>,
    },
}

/// Edits in order; each edit's offsets are in the text the edits before it left.
///
/// A teammate who renames the suite to `"roundMoney: cents"` and adds a test of 91 bytes between
/// the two tests makes the change "insert `: cents` at 59, then insert the test at 157". The
/// second offset is 150 in the old text; it is 157 because the first edit added 7 bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub edits: Vec<Edit>,
}

/// Why a change could not be applied.
#[derive(Debug, PartialEq, Eq)]
pub enum EditError {
    /// An edit names a range the text does not have, or one that splits a character.
    Text(TextError),
    /// A moved edit's `text` is `text` bytes long, but the `bytes` it names are `bytes` long.
    MovedTextHasAnotherLength { text: usize, bytes: usize },
    /// A moved edit names bytes of the change's old text, but its `text` is other bytes of the
    /// same length. `at` is where the edit inserts. In `(a x)(a y)`, deleting 0 to 5 and then
    /// inserting `(a y)` at 5 as the bytes 0 to 5 is refused with `at: 5`: those bytes are
    /// `(a x)`.
    MovedTextIsNotThoseBytes { at: usize },
    /// A guessed edit's range is not inside its diffed range, as the edits before it left that
    /// range. `at` is where the edit's range starts. A guessed delete of 0 to 5 whose diffed range
    /// is 10 to 10 is refused with `at: 0`.
    GuessedEditOutsideItsDiffedRange { at: usize },
    /// The text given as the one some kept bytes are from, of version `from`, is another text, of
    /// version `given`. In `one two`, with `!` put in at 3, the kept bytes are from `one two`:
    /// `six two` is refused.
    NotTheOldText { from: Version, given: Version },
}

impl From<TextError> for EditError {
    fn from(error: TextError) -> EditError {
        EditError::Text(error)
    }
}

impl Edit {
    /// The range the edit replaces, in the text before it. A moved edit replaces the empty range
    /// at `at`: a paste at 150 replaces 150..150.
    pub fn replaced(&self) -> Range<usize> {
        match self {
            Edit::Exact { range, .. } | Edit::Guessed { range, .. } => range.clone(),
            Edit::Moved { at, .. } => *at..*at,
        }
    }

    /// The text the edit puts in place of the range it replaces.
    pub fn inserted(&self) -> &str {
        match self {
            Edit::Exact { text, .. } | Edit::Guessed { text, .. } | Edit::Moved { text, .. } => {
                text
            }
        }
    }

    /// Refuses a moved edit whose text is not as long as the bytes it names, as it cannot be
    /// those bytes.
    pub(super) fn check_moved_length(&self) -> Result<(), EditError> {
        match self {
            Edit::Moved { text, bytes, .. } if text.len() != bytes.len() => {
                Err(EditError::MovedTextHasAnotherLength {
                    text: text.len(),
                    bytes: bytes.len(),
                })
            }
            _ => Ok(()),
        }
    }
}
