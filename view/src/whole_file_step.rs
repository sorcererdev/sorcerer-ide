//! The way from a block to its whole file and back: what the core is asked for, and the line that the cursor stays on.

use sorcerer_ide::protocol::messages::{Request, WireBlock, WirePlace};

use crate::choosing::WHOLE_FILE;
use crate::out_of_date::is_up_to_date;
use crate::selections::position::Position;

/// What `whole_file` asks for in the block with the cursor. In block 1, the function `now` of a file, that is the whole
/// file. In block 3, that whole file, it is block 1 again.
pub(crate) struct WholeFileStep {
    to: Shown,
    /// The block with the cursor, and its file.
    block: u64,
    file: String,
    kept: LineKept,
}

/// What is to be shown in the place of the block with the cursor.
enum Shown {
    TheWholeFile,
    TheBlocksOfBefore,
}

/// The line of a file that the cursor is on, for it to be on the same one in another block of that file, and on the same
/// row of the window.
#[derive(Clone)]
pub(crate) struct LineKept {
    file: String,
    /// Counted from 1.
    line: usize,
    /// How many bytes into the line the cursor is. With `None` it goes to the first character that is not blank.
    bytes_in: Option<usize>,
    /// How many rows the cursor is below the top row of the window. `None` where it is not in the window.
    rows_above: Option<usize>,
}

impl WholeFileStep {
    /// What to ask for with the cursor at `byte` of `block`, `rows_above` rows below the top row of the window.
    pub(crate) fn from(block: &WireBlock, byte: usize, rows_above: Option<usize>) -> WholeFileStep {
        let to = match block.kind == WHOLE_FILE {
            true => Shown::TheBlocksOfBefore,
            false => Shown::TheWholeFile,
        };
        WholeFileStep {
            to,
            block: block.number,
            file: block.file.clone(),
            kept: LineKept::at(block, byte, rows_above),
        }
    }

    pub(crate) fn request(&self, document: &str) -> Request {
        let document = document.to_string();
        match self.to {
            Shown::TheWholeFile => Request::AddBlock {
                document,
                file: self.file.clone(),
                node: None,
                at: None,
                place: WirePlace::Below(self.block),
            },
            Shown::TheBlocksOfBefore => Request::ShrinkBlock {
                document,
                block: self.block,
            },
        }
    }

    /// The number of the block with the cursor.
    pub(crate) fn block(&self) -> u64 {
        self.block
    }

    pub(crate) fn into_the_line_kept(self) -> LineKept {
        self.kept
    }
}

impl LineKept {
    fn at(block: &WireBlock, byte: usize, rows_above: Option<usize>) -> LineKept {
        let above = block.text.get(..byte).unwrap_or(&block.text);
        let line_start = above.rfind('\n').map_or(0, |end| end + 1);
        LineKept {
            file: block.file.clone(),
            line: block.lines.0 + above.matches('\n').count(),
            bytes_in: Some(above.len() - line_start),
            rows_above,
        }
    }

    /// The beginning of line `line` of `file`, for the cursor to go to from anywhere.
    pub(crate) fn beginning_of(file: &str, line: usize) -> LineKept {
        LineKept {
            file: file.to_string(),
            line,
            bytes_in: None,
            rows_above: None,
        }
    }

    /// Where the place is in the first of `blocks` that has the line, or `None` where none has it. In a line that is
    /// shorter by now it is at the end.
    pub(crate) fn within(&self, blocks: &[WireBlock]) -> Option<Position> {
        let has_the_line = |block: &&WireBlock| {
            let (first, last) = block.lines;
            block.file == self.file && is_up_to_date(block) && (first..=last).contains(&self.line)
        };
        let block = blocks.iter().find(has_the_line)?;
        let mut lines = block.text.split_inclusive('\n');
        let above: usize = lines
            .by_ref()
            .take(self.line - block.lines.0)
            .map(str::len)
            .sum();
        let line = lines.next().unwrap_or_default().trim_end_matches('\n');
        let blanks = line.len() - line.trim_start_matches([' ', '\t']).len();
        Some(Position {
            block: block.number,
            byte: above + line.floor_char_boundary(self.bytes_in.unwrap_or(blanks)),
        })
    }

    pub(crate) fn rows_above(&self) -> Option<usize> {
        self.rows_above
    }
}
