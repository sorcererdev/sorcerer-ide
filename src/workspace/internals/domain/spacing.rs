//! The blank lines beside a unit, which an insert copies and a delete tidies (§5.3).

use super::open_file::OpenFile;
use super::unit::Unit;

/// The blank lines directly above the unit, or `None` when nothing beside it stands above: the
/// first method of an `impl` has the brace above it, not a neighbour.
///
/// In `fn a() {}`, a blank line and `fn b() {}`, the unit of `b` has `Some(1)` and the unit of
/// `a` has `None`.
pub fn blank_lines_above(file: &OpenFile, unit: &Unit) -> Option<usize> {
    let around = parent_of(file, unit)?;
    let nodes = file.tree.nodes();
    let has_a_neighbour = (0..nodes.len() as u32)
        .filter(|position| nodes[*position as usize].parent == Some(around))
        .any(|position| file.lines(position).1 < unit.first_line);
    let lines_up = (1..unit.first_line).rev();
    has_a_neighbour.then(|| lines_up.take_while(|line| is_blank(file, *line)).count())
}

/// The blank lines directly below the unit, counted from its bottom, or `None` when no node
/// beside it stands below. The comment after a node is part of its unit, so it is no neighbour.
///
/// In `fn a() {}`, a blank line and `fn b() {}`, the unit of `a` has `Some(1)` and the unit of
/// `b` has `None`.
pub fn blank_lines_below(file: &OpenFile, unit: &Unit) -> Option<usize> {
    let around = parent_of(file, unit)?;
    let nodes = file.tree.nodes();
    let has_a_neighbour = (0..nodes.len() as u32)
        .filter(|position| nodes[*position as usize].parent == Some(around))
        .any(|position| file.lines(position).0 > unit.bottom);
    let lines_down = unit.bottom + 1..;
    has_a_neighbour.then(|| lines_down.take_while(|line| is_blank(file, *line)).count())
}

/// The node the unit's nodes are beside: the parent of the outermost node that starts where the
/// unit does. The file's root and the grammar's root, which have no sibling, are skipped.
fn parent_of(file: &OpenFile, unit: &Unit) -> Option<u32> {
    let start = file.line_range(unit.first_line).start + unit.indent.len();
    file.tree
        .nodes()
        .iter()
        .find(|node| node.range.start == start && node.parent.is_some_and(|parent| parent >= 1))
        .and_then(|node| node.parent)
}

fn is_blank(file: &OpenFile, line: usize) -> bool {
    file.slice(file.line_range(line)).trim().is_empty()
}
