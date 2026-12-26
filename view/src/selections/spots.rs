//! Walking the text of the document one character at a time, over line ends and from block to
//! block, as the word motions and the objects do.

use crate::selections::position::Position;
use crate::selections::text::DocumentText;

/// What a character is to a word: a blank, a letter, a digit or `_`, or anything else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Class {
    Blank,
    Letter,
    Punctuation,
}

impl Class {
    /// The class of `character`: a space or a tab is `Blank`, `e`, `7` and `_` are `Letter`, and
    /// `.` is `Punctuation`.
    ///
    /// Any character that Unicode counts as white space is `Blank`, a no-break space and an
    /// ideographic space too: the reference editor does the same for its words (`ab` and `cd`
    /// with a no-break space between them are two words). Only the line's first non-blank and the
    /// blanks that go with a quote are limited to the space and the tab, as it does there.
    ///
    /// The class is of one `char`, so a combining mark, which is not a letter, splits a word: `e`
    /// and U+0301 (a decomposed `é`) are two runs.
    pub(crate) fn of(character: char) -> Class {
        if character.is_whitespace() {
            Class::Blank
        } else if character.is_alphanumeric() || character == '_' {
            Class::Letter
        } else {
            Class::Punctuation
        }
    }
}

/// A place in the lines of the document: at a character, or at a line's end, which stands for
/// the line end itself. Each line has one, and an empty line has only that. Going on from the
/// end of a line comes to the start of the next, even in another block.
///
/// In version A of `fixed_clock.rs`, byte 1036 is the last character of line 36, the spot after
/// it is its end, at byte 1037, and the one after that is the start of line 37, at byte 1038.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Spot {
    line: usize,
    at: Position,
}

impl Spot {
    /// The spot at `position`; `None` where there is no such place (a block that is gone or has
    /// no text, or a byte inside a character).
    pub(crate) fn of(position: Position, text: &DocumentText) -> Option<Spot> {
        Some(Spot {
            line: text.number_of_line_at(position)?,
            at: position,
        })
    }

    /// The spot at the start of line `number` of the document, if it has such a line.
    pub(crate) fn at_the_start_of(number: usize, text: &DocumentText) -> Option<Spot> {
        let line = text.line(number)?;
        Some(Spot {
            line: number,
            at: line.at(line.start()),
        })
    }

    /// Where the spot is.
    pub(crate) fn position(self) -> Position {
        self.at
    }

    /// The number of the line the spot is on, from 0 at the document's first line.
    pub(crate) fn line_number(self) -> usize {
        self.line
    }

    /// The character at the spot; `None` at a line's end.
    pub(crate) fn character(self, text: &DocumentText) -> Option<char> {
        text.line(self.line)?.character_at(self.at.byte)
    }

    /// The class of the character at the spot. A line's end is a blank.
    pub(crate) fn class(self, text: &DocumentText) -> Class {
        self.character(text).map_or(Class::Blank, Class::of)
    }

    /// Whether the spot is on a line with no characters.
    pub(crate) fn is_on_an_empty_line(self, text: &DocumentText) -> bool {
        text.line(self.line)
            .is_some_and(|line| line.bytes().is_empty())
    }

    /// The spot after this one: the next character, then the line's end, then the start of the
    /// next line. `None` at the end of the last line.
    pub(crate) fn next(self, text: &DocumentText) -> Option<Spot> {
        let line = text.line(self.line)?;
        match line.forward(self.at.byte, 1) {
            Some(byte) => Some(Spot {
                line: self.line,
                at: line.at(byte),
            }),
            None => Spot::at_the_start_of(self.line + 1, text),
        }
    }

    /// The spot before this one: the previous character, or at a line's start the end of the line
    /// above. `None` at the start of the first line.
    pub(crate) fn previous(self, text: &DocumentText) -> Option<Spot> {
        let line = text.line(self.line)?;
        match line.back(self.at.byte, 1) {
            Some(byte) => Some(Spot {
                line: self.line,
                at: line.at(byte),
            }),
            None => {
                let above = text.line(self.line.checked_sub(1)?)?;
                Some(Spot {
                    line: self.line - 1,
                    at: above.at(above.end()),
                })
            }
        }
    }
}
