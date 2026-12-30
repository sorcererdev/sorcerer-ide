//! What goes when a unit is deleted: its lines, and the blank lines beside it that would be left
//! doubled or stranded (§5.3).

use std::ops::Range;

use super::line_edit::LineEdit;
use super::line_facts::LineFacts;
use super::open_file::{OpenFile, SettledFile};
use super::refusal::Refusal;
use super::spacing::{
    blank_lines_above, blank_lines_below, blank_lines_directly_above, blank_lines_directly_below,
};
use super::unit::{Unit, node_stood_for, unit_of};
use crate::kernel::hash::Hash;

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
    /// The node of the unit.
    node: u32,
}

impl Deletion {
    /// `unit` with the blank lines beside it that go too. When the unit has the last line of a
    /// file with no final line end, the line above keeps its own, so the file then ends with one.
    pub fn of(file: &SettledFile, unit: &Unit) -> Deletion {
        let (above, below) = blank_lines_that_go(file, unit);
        let lines = (unit.first_line, unit.last_line);
        Deletion {
            lines,
            text: without_final_line_end(file.slice(bytes_of_lines(file, lines))),
            range: bytes_of_lines(file, (unit.first_line - above, unit.last_line + below)),
            node: unit.node,
        }
    }

    /// The removal of those bytes, as an edit.
    pub fn edit(&self) -> LineEdit {
        LineEdit {
            range: self.range.clone(),
            bytes: String::new(),
            node: self.node,
        }
    }

    /// The hash of the text of the unit's lines. The blank lines beside them do not count.
    pub fn lines_hash(&self) -> Hash {
        Hash::of(&[self.text.as_bytes()])
    }
}

/// How many of the blank lines directly above the unit go with it, and how many of those directly
/// below.
///
/// - Between two neighbors, those above go when there are some below too, so the two gaps do not
///   become one double gap. Of three blank lines above and two below, the two are left.
/// - The first of its siblings takes those below it, and the last those above it, so that no
///   block starts or ends with a blank line.
/// - An only child takes both: `impl D {}` with one method and a blank line on each side of it is
///   left with no line inside.
fn blank_lines_that_go(file: &SettledFile, unit: &Unit) -> (usize, usize) {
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

/// The unit that goes when the node at `node` is deleted: that of the node it stands for (see `node_stood_for`), or
/// why it cannot go.
pub fn unit_that_goes(file: &SettledFile, node: u32, facts: &LineFacts) -> Result<Unit, Refusal> {
    unit_of(file, node_stood_for(file, node), facts)
}

/// The bytes from the start of the first line to the end of the last, its line end included.
pub fn bytes_of_lines(file: &OpenFile, (first, last): (usize, usize)) -> Range<usize> {
    file.line_range(first).start..file.line_range(last).end
}

fn without_final_line_end(text: String) -> String {
    let line = text.strip_suffix('\n').unwrap_or(&text);
    line.strip_suffix('\r').unwrap_or(line).to_string()
}
