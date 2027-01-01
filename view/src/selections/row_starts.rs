//! Where a long line goes on in the next row. This is the one place that breaks a line: everything else asks where the
//! rows begin.

use std::iter::successors;
use std::ops::Range;

use unicode_width::UnicodeWidthChar;

use crate::color::language_of_file::{Language, language_of_file};
use crate::selections::hidden_indent::HiddenIndent;
use crate::selections::text::{LineStarts, TAB_WIDTH, column_after};

/// The columns of a window that no text is put in: one for the blank that a row is broken after, and one for a cursor
/// at the end of a line.
const SPARE_COLUMNS: usize = 2;

/// How much further in than its line a row begins that goes on with a line of code.
const FURTHER_IN: usize = 2;

/// How much further in a block is drawn than the one that it is under.
const DEEPER_BY: usize = 2;

/// How many columns in a block at `depth` is drawn in a window of so many `columns`: 2 for each level, and a third of the
/// window at most, so a block that is very deep has room for its text. In 40 columns depth 1 is at 2 and depth 9 at 13.
pub(crate) fn inset_of(depth: usize, columns: Option<usize>) -> usize {
    let at_most = columns.map_or(usize::MAX, |columns| columns / 3);
    (depth * DEEPER_BY).min(at_most)
}

/// How much a row holds. The default is endless: no width is known yet, and every line is one row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Room {
    /// A letter takes one cell and a character of Chinese two.
    cells: usize,
    /// How much further in than its line a row begins that goes on with it.
    further_in: usize,
    /// How many columns in the whole block is drawn, as it is below another. The cells begin behind them.
    inset: usize,
}

impl Default for Room {
    fn default() -> Room {
        Room::for_prose(usize::MAX)
    }
}

impl Room {
    /// That of a row of `file` in a window with so many `columns`: 118 cells of 120. The narrowest has one cell.
    pub fn in_a_window(columns: usize, file: &str) -> Room {
        let further_in = match language_of_file(file) {
            // The lines of prose have no shape that rows further in would keep.
            None | Some(Language::Markdown) => 0,
            Some(Language::Rust | Language::Toml | Language::Json | Language::Yaml) => FURTHER_IN,
        };
        Room {
            cells: columns.saturating_sub(SPARE_COLUMNS).max(1),
            further_in,
            inset: 0,
        }
    }

    /// `cells` cells, at least 1, for lines whose rows all begin at the indentation of the line.
    pub fn for_prose(cells: usize) -> Room {
        Room {
            cells,
            further_in: 0,
            inset: 0,
        }
    }

    /// The same with each row `inset` columns further in, and so with less room for it: 36 cells of 38 for an inset of 2.
    pub fn further_in_by(self, inset: usize) -> Room {
        Room {
            cells: self.cells.saturating_sub(inset).max(1),
            inset,
            ..self
        }
    }

    /// How many columns in each row begins. Nothing of the text is there.
    pub(crate) fn inset(self) -> usize {
        self.inset
    }

    /// The column at which the rows begin that go on with the line `drawn`: that of its first character and a little
    /// further in, but never more than half the room. For `    let now` in 20 cells it is 6.
    pub fn hang_of(self, drawn: &str) -> usize {
        let blanks = drawn
            .bytes()
            .take(self.cells)
            .take_while(|byte| matches!(byte, b' ' | b'\t'));
        let indentation = blanks.map(char::from).fold(0, column_after);
        (indentation + self.further_in).min(self.cells / 2)
    }

    /// The bytes of each row of one line as it is `drawn`, in order and with none left out. An empty line has one row.
    ///
    /// A row ends behind the last blank that fits, if text is before that in the row, and otherwise behind the last
    /// character that fits. In 7 cells `one two three four` is `one two `, `three ` and `four`: a blank at the end may
    /// take one cell more. A row has at least one character, however wide.
    pub fn rows_of(self, drawn: &str) -> impl Iterator<Item = Range<usize>> {
        let first = if self.surely_holds(drawn) {
            drawn.len()
        } else {
            self.length_of_a_row(drawn, 0)
        };
        let goes_on = first < drawn.len();
        let hang = if goes_on { self.hang_of(drawn) } else { 0 };
        successors(Some(0..first), move |row| {
            let left = &drawn[row.end..];
            let length = (!left.is_empty()).then(|| self.length_of_a_row(left, hang))?;
            Some(row.end..row.end + length)
        })
    }

    /// Whether `drawn` fits because of its length alone. No byte takes more cells than a tab, and without one no
    /// text takes more cells than it has bytes.
    fn surely_holds(self, drawn: &str) -> bool {
        drawn.len().saturating_mul(TAB_WIDTH) <= self.cells
            || (drawn.len() <= self.cells && !drawn.as_bytes().contains(&b'\t'))
    }

    /// How many bytes of `left`, which is not empty, are on a row that begins at column `hang`.
    fn length_of_a_row(self, left: &str, hang: usize) -> usize {
        let fits = self.cells - hang;
        let bytes = left.as_bytes();
        let and_a_blank = &bytes[..bytes.len().min(fits.saturating_add(1))];
        if and_a_blank.iter().all(|byte| matches!(byte, b' '..=b'~')) {
            length_of_one_cell_each(and_a_blank, fits)
        } else {
            self.length_character_by_character(left, hang)
        }
    }

    /// The same for any text. It gives what [`length_of_one_cell_each`] does where both can tell.
    fn length_character_by_character(self, left: &str, hang: usize) -> usize {
        // A tab goes by the column, and there a wide character is one.
        let (mut column, mut cells) = (hang, hang);
        let mut has_text = false;
        let mut behind_a_blank = None;
        for (at, character) in left.char_indices() {
            let next = column_after(column, character);
            cells += match character {
                '\t' => next - column,
                _ => character.width().unwrap_or(1),
            };
            column = next;
            let is_blank = matches!(character, ' ' | '\t');
            if at > 0 && cells > self.cells.saturating_add(usize::from(is_blank)) {
                return behind_a_blank.unwrap_or(at);
            }
            if is_blank && has_text {
                behind_a_blank = Some(at + 1);
            }
            has_text |= !is_blank;
        }
        left.len()
    }
}

/// How many bytes are on a row with room for `fits` of them, where each takes one cell. `bytes` are the next ones, one
/// more than fit, or fewer where the line ends before.
fn length_of_one_cell_each(bytes: &[u8], fits: usize) -> usize {
    if bytes.len() <= fits {
        return bytes.len();
    }
    let last_blank = bytes.iter().rposition(|byte| *byte == b' ');
    let has_text_before = |blank: &usize| bytes[..*blank].iter().any(|byte| *byte != b' ');
    let cut = fits + usize::from(bytes[fits] == b' ');
    last_blank
        .filter(has_text_before)
        .map_or(cut, |blank| blank + 1)
}

/// Where each row of a block's text begins: at each line, and where a long line goes on. With 7 cells for a row,
/// `one two three\nfour` has rows at 0, 8 and 14.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RowStarts {
    starts: Vec<usize>,
    room: Room,
}

impl RowStarts {
    /// Those of a text whose lines begin at `lines`, each on one row.
    pub(crate) fn one_for_each(lines: &[usize]) -> RowStarts {
        RowStarts {
            starts: lines.to_vec(),
            room: Room::default(),
        }
    }

    /// Those of `text`, whose lines begin at `lines` and hide `hidden`, with `room` for each row. What is hidden takes
    /// no cell. The first row of a line begins where the line does in the file.
    pub fn of(text: &str, lines: &LineStarts, hidden: &HiddenIndent, room: Room) -> RowStarts {
        let mut starts = Vec::with_capacity(lines.count());
        // Of the lines only their bytes are asked for, so any number will do for the block.
        for line in (0..lines.count()).filter_map(|index| lines.line(0, text, index, hidden)) {
            starts.push(line.start());
            let going_on = room.rows_of(line.drawn_text()).skip(1);
            starts.extend(going_on.map(|row| line.edge() + row.start));
        }
        RowStarts { starts, room }
    }

    /// How many rows there are.
    pub fn count(&self) -> usize {
        self.starts.len()
    }

    /// Which row `byte` is on, from 0: the one that begins with it, or the last that begins before it.
    pub(crate) fn index_of(&self, byte: usize) -> Option<usize> {
        self.starts
            .partition_point(|start| *start <= byte)
            .checked_sub(1)
    }

    /// The byte that row `index`, from 0, begins with.
    pub(crate) fn start_of(&self, index: usize) -> Option<usize> {
        self.starts.get(index).copied()
    }

    /// What the lines were broken for.
    pub(crate) fn room(&self) -> Room {
        self.room
    }
}
