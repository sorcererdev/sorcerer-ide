//! Text: the contents of one file. A text never changes; an edit gives a new text and leaves the
//! old one as it was. Positions are byte offsets, and an offset that would split a character is
//! refused.

use std::fmt;
use std::ops::Range;
use std::sync::OnceLock;

use crop::Rope;

use super::hash::{Hash, Version};

/// The contents of one file, kept so that an edit in the middle is cheap and the old text stays
/// whole.
///
/// ```
/// use sorcerer_ide::kernel::text::Text;
///
/// let before = Text::new("one two");
/// let after = before.replace(4..7, "three").unwrap();
/// assert_eq!(before.to_string(), "one two");
/// assert_eq!(after.to_string(), "one three");
/// ```
#[derive(Clone, Debug)]
pub struct Text {
    rope: Rope,
    /// The version, worked out the first time it is asked for. A text never changes, so the
    /// answer never does.
    version: OnceLock<Version>,
}

/// Why an offset or a range was refused.
#[derive(Debug, PartialEq, Eq)]
pub enum TextError {
    /// The offset is past the end of a text of `len` bytes.
    OutOfRange { offset: usize, len: usize },
    /// The offset is in the middle of a character, such as the second byte of `€`.
    InsideACharacter { offset: usize },
    /// The range ends before it starts.
    Backwards { start: usize, end: usize },
}

/// A place in a text as people count it.
pub struct LineColumn {
    /// The line, counted from 1.
    pub line: usize,
    /// The bytes between the start of the line and the place, counted from 0.
    pub column: usize,
}

impl Text {
    /// A text with the given contents.
    pub fn new(text: &str) -> Text {
        Text {
            rope: Rope::from(text),
            version: OnceLock::new(),
        }
    }

    /// The length in bytes.
    pub fn len(&self) -> usize {
        self.rope.byte_len()
    }

    /// Whether the text has no bytes.
    pub fn is_empty(&self) -> bool {
        self.rope.is_empty()
    }

    /// The hash of the whole text. Two texts with the same bytes have the same version, however
    /// they were made: a text edited and edited back has the first version again. The hash is
    /// worked out once per text and remembered; a text made by `replace` starts without it.
    pub fn version(&self) -> Version {
        *self.version.get_or_init(|| {
            let pieces = self.rope.chunks().map(str::as_bytes);
            Version::from_hash(Hash::of_pieces(self.len(), pieces))
        })
    }

    /// The bytes of `range` as a string. `slice(12..15)` of `it("formats €4.20")` is `"€"`;
    /// `slice(12..13)` is refused, as byte 13 is inside the `€`.
    pub fn slice(&self, range: Range<usize>) -> Result<String, TextError> {
        self.check_range(&range)?;
        Ok(self.rope.byte_slice(range).to_string())
    }

    /// A new text with `range` replaced by `with`. Inserting is a replace of an empty range, and
    /// an insert at `len()` adds to the end.
    pub fn replace(&self, range: Range<usize>, with: &str) -> Result<Text, TextError> {
        self.check_range(&range)?;
        let mut rope = self.rope.clone();
        rope.replace(range, with);
        Ok(Text {
            rope,
            version: OnceLock::new(),
        })
    }

    /// The line and column of a byte offset. The offset `len()` is allowed: after a final line
    /// end it is the start of one more, empty line.
    ///
    /// ```
    /// use sorcerer_ide::kernel::text::Text;
    ///
    /// let place = Text::new("ab\ncd").line_column(4).unwrap();
    /// assert_eq!((place.line, place.column), (2, 1));
    /// ```
    pub fn line_column(&self, offset: usize) -> Result<LineColumn, TextError> {
        self.check_offset(offset)?;
        let line_from_0 = self.rope.line_of_byte(offset);
        Ok(LineColumn {
            line: line_from_0 + 1,
            column: offset - self.rope.byte_of_line(line_from_0),
        })
    }

    /// The offset where `line` (counted from 1) starts, or `None` if the text has no such line.
    /// A text that ends with a line end has one more, empty line after it.
    pub fn start_of_line(&self, line: usize) -> Option<usize> {
        let last_line = self.rope.line_of_byte(self.len()) + 1;
        let in_the_text = (1..=last_line).contains(&line);
        in_the_text.then(|| self.rope.byte_of_line(line - 1))
    }

    fn check_range(&self, range: &Range<usize>) -> Result<(), TextError> {
        if range.start > range.end {
            return Err(TextError::Backwards {
                start: range.start,
                end: range.end,
            });
        }
        self.check_offset(range.start)?;
        self.check_offset(range.end)
    }

    fn check_offset(&self, offset: usize) -> Result<(), TextError> {
        if offset > self.len() {
            return Err(TextError::OutOfRange {
                offset,
                len: self.len(),
            });
        }
        if !self.rope.is_char_boundary(offset) {
            return Err(TextError::InsideACharacter { offset });
        }
        Ok(())
    }
}

impl fmt::Display for Text {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.rope
            .chunks()
            .try_for_each(|chunk| formatter.write_str(chunk))
    }
}

impl PartialEq for Text {
    /// Texts are equal when their bytes are.
    fn eq(&self, other: &Text) -> bool {
        self.rope == other.rope
    }
}

impl Eq for Text {}
