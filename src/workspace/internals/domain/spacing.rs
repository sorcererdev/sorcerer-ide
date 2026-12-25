//! The blank lines beside a unit, which an insert copies and a delete tidies (§5.3).

use super::open_file::OpenFile;
use super::unit::Unit;

/// The blank lines directly above the unit, or `None` when nothing beside it stands above: the
/// first method of an `impl` has the brace above it, not a neighbour.
///
/// In `fn a() {}`, a blank line and `fn b() {}`, the unit of `b` has `Some(1)` and the unit of
/// `a` has `None`.
pub fn blank_lines_above(file: &OpenFile, unit: &Unit) -> Option<usize> {
    let around = file.tree.nodes()[unit.bottom as usize].parent?;
    let first_sibling = around + 1;
    let has_a_neighbour = file.lines(first_sibling).1 < unit.first_line;
    let lines_up = (1..unit.first_line).rev();
    has_a_neighbour.then(|| lines_up.take_while(|line| is_blank(file, *line)).count())
}

/// The blank lines directly below the unit, or `None` when no node beside it stands below. The
/// comment after a node is part of its unit, so it is no neighbour.
///
/// In `fn a() {}`, a blank line and `fn b() {}`, the unit of `a` has `Some(1)` and the unit of
/// `b` has `None`.
pub fn blank_lines_below(file: &OpenFile, unit: &Unit) -> Option<usize> {
    let nodes = file.tree.nodes();
    let node = &nodes[unit.bottom as usize];
    let has_a_neighbour = node.end < nodes[node.parent? as usize].end;
    let lines_down = unit.last_line + 1..;
    has_a_neighbour.then(|| lines_down.take_while(|line| is_blank(file, *line)).count())
}

fn is_blank(file: &OpenFile, line: usize) -> bool {
    file.slice(file.line_range(line)).trim().is_empty()
}
