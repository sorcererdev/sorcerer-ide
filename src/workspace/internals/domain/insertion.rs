//! Where new text goes beside a unit, and every byte that goes in with it: its indent, its line
//! ends and its blank lines (§5.3).

use std::ops::Range;

use crate::kernel::edit::{Change, Edit};
use crate::kernel::kept::{Applied, Kept};
use crate::kernel::text::Text;

use super::open_file::OpenFile;
use super::unit::Unit;

/// A text put on lines of its own beside a unit. It joins that unit: it takes its indent, and as
/// many blank lines go between the two as the unit has on its other side.
///
/// In version A of `tests/clock.rs` the second test is lines 24 to 35, with one blank line above
/// it. A test of 7 lines after it goes in at byte 1,266, the start of line 36, as one blank line
/// and then the test, on lines 37 to 43. The blank line that was below the second test is now
/// below the new one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Insertion {
    /// The offset the bytes go in at: always the start of a line, or the end of the text. The
    /// Rust grammar counts the line end as part of a doc comment, so text put in before a line
    /// end could land inside the comment and change it.
    at: usize,
    /// Every byte that goes in.
    bytes: String,
    /// The text with the indent of its first line and no final line end.
    pub block: String,
    /// The line the block starts on, once it is in.
    first_line: usize,
}

impl Insertion {
    /// `text` below `unit`, the unit of the node at `position`. `text` has no white space at its
    /// ends. When the unit's last line has no line end, being the last of the file, the text gets
    /// one before it and none after, so the file still ends without one.
    pub fn after(file: &OpenFile, position: u32, unit: &Unit, text: &str) -> Insertion {
        let blank_lines = blank_lines_above(file, position, unit)
            .or_else(|| blank_lines_below(file, position, unit))
            .unwrap_or(0);
        let line_end = line_end_beside(file, unit);
        let gap = line_end.repeat(blank_lines);
        let block = format!("{}{text}", unit.indent);
        let bytes = match line_end_of(file, unit.last_line) {
            Some(_) => format!("{gap}{block}{line_end}"),
            None => format!("{line_end}{gap}{block}"),
        };
        Insertion {
            at: file.line_range(unit.last_line).end,
            bytes,
            block,
            first_line: unit.last_line + blank_lines + 1,
        }
    }

    /// `text` above `unit`, the mirror of [`Insertion::after`]. Before the third `use` of
    /// `tests/clock.rs`, which has a `use` directly above it and a blank line below, the text
    /// goes in with one blank line between them.
    pub fn before(file: &OpenFile, position: u32, unit: &Unit, text: &str) -> Insertion {
        let blank_lines = blank_lines_below(file, position, unit)
            .or_else(|| blank_lines_above(file, position, unit))
            .unwrap_or(0);
        let line_end = line_end_beside(file, unit);
        let gap = line_end.repeat(blank_lines);
        let block = format!("{}{text}", unit.indent);
        Insertion {
            at: file.line_range(unit.first_line).start,
            bytes: format!("{block}{line_end}{gap}"),
            block,
            first_line: unit.first_line,
        }
    }

    /// The first and last lines of the block once it is in, both included.
    pub fn lines(&self) -> (usize, usize) {
        let line_ends_inside = self.block.matches('\n').count();
        (self.first_line, self.first_line + line_ends_inside)
    }

    /// `text`, the file's, with the bytes put in: one exact edit, so every node beside it is
    /// followed for certain.
    pub fn applied_to(&self, text: &Text) -> Applied {
        let edit = Edit::Exact {
            range: self.at..self.at,
            text: self.bytes.clone(),
        };
        Kept::of_change(text, &Change { edits: vec![edit] })
            .expect("a line of the text starts and ends on character boundaries inside it")
    }

    /// The outermost of the new nodes of `file`, the file with the bytes in: those that lie
    /// inside the bytes and whose parent does not. A test put in gives two, its `#[test]` and
    /// its function.
    pub fn new_nodes(&self, file: &OpenFile) -> Vec<u32> {
        let put_in = self.at..self.at + self.bytes.len();
        let nodes = file.tree.nodes();
        let is_new = |position: u32| lies_inside(&nodes[position as usize].range, &put_in);
        (0..nodes.len() as u32)
            .filter(|position| is_new(*position))
            .filter(|position| !nodes[*position as usize].parent.is_some_and(is_new))
            .collect()
    }
}

fn lies_inside(inner: &Range<usize>, outer: &Range<usize>) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}

/// The blank lines directly above the unit, or `None` when nothing beside it stands above: the
/// first method of an `impl` has the brace above it, not a neighbour.
fn blank_lines_above(file: &OpenFile, position: u32, unit: &Unit) -> Option<usize> {
    let around = file.tree.nodes()[position as usize].parent?;
    let first_sibling = around + 1;
    let has_a_neighbour = file.lines(first_sibling).1 < unit.first_line;
    let lines_up = (1..unit.first_line).rev();
    has_a_neighbour.then(|| lines_up.take_while(|line| is_blank(file, *line)).count())
}

/// The blank lines directly below the unit, or `None` when no node beside it stands below. A
/// later sibling always does, since the unit has its last line to itself.
fn blank_lines_below(file: &OpenFile, position: u32, unit: &Unit) -> Option<usize> {
    let nodes = file.tree.nodes();
    let node = &nodes[position as usize];
    let has_a_neighbour = node.end < nodes[node.parent? as usize].end;
    let lines_down = unit.last_line + 1..;
    has_a_neighbour.then(|| lines_down.take_while(|line| is_blank(file, *line)).count())
}

fn is_blank(file: &OpenFile, line: usize) -> bool {
    file.slice(file.line_range(line)).trim().is_empty()
}

/// The line end for new lines beside `unit`: the one its last line has, else the one of the
/// file's first line, else `\n`. So a file with `\r\n` gets `\r\n`, even after a last line that
/// has no line end.
fn line_end_beside(file: &OpenFile, unit: &Unit) -> &'static str {
    line_end_of(file, unit.last_line)
        .or_else(|| line_end_of(file, 1))
        .unwrap_or("\n")
}

/// The line end `line` has, or `None` for a last line without one.
fn line_end_of(file: &OpenFile, line: usize) -> Option<&'static str> {
    let text = file.slice(file.line_range(line));
    ["\r\n", "\n"]
        .into_iter()
        .find(|line_end| text.ends_with(line_end))
}
