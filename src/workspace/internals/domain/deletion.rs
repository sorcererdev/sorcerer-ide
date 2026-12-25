//! What goes when a unit is deleted: its lines, and the blank lines beside it that would be left
//! doubled or stranded (§5.3).

use std::ops::Range;

use crate::kernel::edit::{Change, Edit};
use crate::kernel::kept::{Applied, Kept};
use crate::kernel::text::Text;

use super::open_file::OpenFile;
use super::spacing::{
    blank_lines_above, blank_lines_below, blank_lines_directly_above, blank_lines_directly_below,
};
use super::unit::Unit;

/// A unit taken out of its file in whole lines, each with its line end, with some of the blank
/// lines beside it.
///
/// In version B of `tests/clock.rs` the last test is lines 45 to 50. Nothing stands below it, so
/// blank line 44 above it goes too: 207 bytes in all. In version C the `use` on line 9 has a
/// `use` directly above it and another below: its 65 bytes go and nothing more.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Deletion {
    /// The unit's first and last lines, both included. The blank lines that go are left out.
    pub lines: (usize, usize),
    /// The text of those lines, indent included, with no final line end.
    pub text: String,
    /// The bytes to remove: those lines and the blank lines that go with them.
    range: Range<usize>,
}

impl Deletion {
    /// `unit` with the blank lines beside it that go too. When the unit has the last line of a
    /// file with no final line end, the line above keeps its own, so the file then ends with one.
    pub fn of(file: &OpenFile, unit: &Unit) -> Deletion {
        let (above, below) = blank_lines_that_go(file, unit);
        let lines = (unit.first_line, unit.last_line);
        Deletion {
            lines,
            text: without_final_line_end(file.slice(bytes_of_lines(file, lines))),
            range: bytes_of_lines(file, (unit.first_line - above, unit.last_line + below)),
        }
    }

    /// `text`, the file's, without those bytes: one exact edit, so every node beside the unit is
    /// followed for certain.
    pub fn applied_to(&self, text: &Text) -> Applied {
        let edit = Edit::Exact {
            range: self.range.clone(),
            text: String::new(),
        };
        Kept::of_change(text, &Change { edits: vec![edit] })
            .expect("a line of the text starts and ends on character boundaries inside it")
    }
}

/// How many of the blank lines directly above the unit go with it, and how many of those directly
/// below.
///
/// - Between two neighbours, those above go when there are some below too, so the two gaps do not
///   become one double gap. Of three blank lines above and two below, the two are left.
/// - The first of its siblings takes those below it, and the last those above it, so that no
///   block starts or ends with a blank line.
/// - An only child takes both: `impl D {}` with one method and a blank line on each side of it is
///   left with no line inside.
fn blank_lines_that_go(file: &OpenFile, unit: &Unit) -> (usize, usize) {
    match (blank_lines_above(file, unit), blank_lines_below(file, unit)) {
        (Some(_), Some(0)) => (0, 0),
        (Some(above), _) => (above, 0),
        (None, Some(below)) => (0, below),
        (None, None) => (
            blank_lines_directly_above(file, unit),
            blank_lines_directly_below(file, unit),
        ),
    }
}

/// The bytes from the start of the first line to the end of the last, its line end included.
fn bytes_of_lines(file: &OpenFile, (first, last): (usize, usize)) -> Range<usize> {
    file.line_range(first).start..file.line_range(last).end
}

fn without_final_line_end(text: String) -> String {
    let line = text.strip_suffix('\n').unwrap_or(&text);
    line.strip_suffix('\r').unwrap_or(line).to_string()
}
