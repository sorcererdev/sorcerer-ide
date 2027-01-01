//! One row of a line: the bytes that are drawn on it, and the column of each.

use std::ops::Range;

use crate::selections::position::Position;
use crate::selections::row_starts::Room;
use crate::selections::text::{Line, column_after};

/// One row of a line. A line that fits has one, which is its first and its last.
///
/// Where 7 cells fit, `one two three` in a file of no language has the rows `one two ` and `three`. A byte is on the
/// row that begins with it and on no other, so a cursor before the `t` of `three` is on the second.
#[derive(Clone, Debug)]
pub struct RowOfText<'a> {
    line: Line<'a>,
    /// Those of its characters, without a line end and without what is hidden.
    bytes: Range<usize>,
    /// The blanks that it is drawn with and that are no text. A first row has none.
    hang: usize,
    /// The blanks before those, which every row of its block has, as that is under another.
    inset: usize,
    is_first: bool,
    is_last: bool,
}

impl<'a> RowOfText<'a> {
    /// The row of `line` that begins with the byte `between.start`, `between.end` being where the row below it begins
    /// or where the text ends. `room` is what the line was broken for.
    pub(crate) fn of(line: Line<'a>, between: Range<usize>, room: Room) -> RowOfText<'a> {
        let is_first = between.start == line.start();
        let is_last = between.end >= line.past_the_line_end();
        let end = if is_last { line.end() } else { between.end };
        RowOfText {
            bytes: between.start.max(line.edge())..end,
            inset: room.inset(),
            hang: if is_first {
                0
            } else {
                room.hang_of(line.drawn_text())
            },
            is_first,
            is_last,
            line,
        }
    }
}

impl RowOfText<'_> {
    /// The position at `byte` of its block.
    pub(crate) fn at(&self, byte: usize) -> Position {
        self.line.at(byte)
    }

    /// Where it begins in the file: for a first row where its line does, before what that hides.
    pub(crate) fn start(&self) -> usize {
        if self.is_first {
            self.line.start()
        } else {
            self.bytes.start
        }
    }

    /// The bytes that are drawn on it.
    pub(crate) fn bytes(&self) -> Range<usize> {
        self.bytes.clone()
    }

    /// How many blanks it is drawn with before its first byte. They are no text.
    pub(crate) fn hang(&self) -> usize {
        self.hang
    }

    /// How many blanks are drawn before that, as its block is under another.
    pub(crate) fn inset(&self) -> usize {
        self.inset
    }

    pub(crate) fn is_first(&self) -> bool {
        self.is_first
    }

    pub(crate) fn is_last(&self) -> bool {
        self.is_last
    }

    /// The last place on it: the line's end on a line's last row, and on any other the row's last character, as the
    /// byte behind that is on the row below.
    pub fn end(&self) -> usize {
        if self.is_last {
            return self.line.end();
        }
        let last = self.text().char_indices().next_back();
        last.map_or(self.bytes.start, |(at, _)| self.bytes.start + at)
    }

    /// The column that `byte` is drawn at, the inset and the hang included. The line end has one column, and all of it is there: in
    /// `a\r\n` bytes 1, 2 and 3 are all at column 1. `byte` must be at a character boundary of the block's text: inside
    /// a character, this panics.
    pub fn column_of(&self, byte: usize) -> usize {
        self.inset + self.column_from(self.begins_at(), byte)
    }

    /// The byte of the character drawn at `column`. In the blanks before it, it is the row's first, and past the last it
    /// is [`RowOfText::end`].
    pub fn byte_at(&self, column: usize) -> usize {
        let column = column.saturating_sub(self.inset);
        self.text()
            .char_indices()
            .scan(self.hang, |end, (at, character)| {
                *end = column_after(*end, character);
                Some((self.bytes.start + at, *end))
            })
            .find(|(_, end)| *end > column)
            .map_or(self.end(), |(at, _)| at)
    }

    /// The columns that each of `stretches`, bytes of the block, takes of this row, without those that take none of
    /// it. A line end is one column past the last character: the whole of line 36 of version A, which has 17
    /// characters, is `0..18`. Where the stretches are in order the row is gone over once, however many there are.
    pub(crate) fn columns_of(&self, stretches: &[Range<usize>]) -> Vec<Range<usize>> {
        let past_the_row = if self.is_last {
            self.line.past_the_line_end()
        } else {
            self.bytes.end
        };
        let columns = stretches.iter().scan(self.begins_at(), |reached, bytes| {
            let from = bytes.start.max(self.bytes.start);
            let to = bytes.end.min(past_the_row);
            if from >= to {
                return Some(None);
            }
            let start = self.column_from(*reached, from);
            let end = self.column_from((from, start), to);
            *reached = (to, end);
            let line_end = usize::from(to > self.bytes.end);
            Some(Some(self.drawn_further_in(start..end + line_end)))
        });
        columns.flatten().collect()
    }

    /// Its first byte and the column of that, without the inset: the stops of a tab are those of the text.
    fn begins_at(&self) -> (usize, usize) {
        (self.bytes.start, self.hang)
    }

    /// `columns` of its text, as they are drawn.
    fn drawn_further_in(&self, columns: Range<usize>) -> Range<usize> {
        self.inset + columns.start..self.inset + columns.end
    }

    /// The column `byte` is drawn at, where the byte and the column of `known` are those of a place on the row. Only
    /// what is between the two is gone over, unless `byte` is before that place.
    fn column_from(&self, known: (usize, usize), byte: usize) -> usize {
        let (known, column) = if known.0 <= byte {
            known
        } else {
            self.begins_at()
        };
        self.text()[self.within(known)..self.within(byte)]
            .chars()
            .fold(column, column_after)
    }

    /// How far into its characters `byte` is.
    fn within(&self, byte: usize) -> usize {
        byte.clamp(self.bytes.start, self.bytes.end) - self.bytes.start
    }

    fn text(&self) -> &str {
        let edge = self.line.edge();
        &self.line.drawn_text()[self.bytes.start - edge..self.bytes.end - edge]
    }
}
